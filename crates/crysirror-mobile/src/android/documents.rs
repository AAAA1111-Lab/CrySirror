// SPDX-License-Identifier: MPL-2.0
//! Android grants one read-only tree. Readers retain a logical name, not a file
//! descriptor for every opened archive. Concurrent pread calls pin their file.
use crysirror_core::{Error, Result, service::*, state::ClientId, vfs::VfsProvider};
use crysirror_network::{Metadata, RemoteStorage};
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JString, JValue},
};
use std::{
    collections::VecDeque,
    fs::File,
    os::{fd::FromRawFd, unix::fs::FileExt},
    sync::{Arc, Mutex},
};

#[derive(Clone)]
pub(super) struct Tree(Arc<Host>);
struct Host {
    vm: JavaVM,
    object: GlobalRef,
    files: Mutex<VecDeque<(String, Arc<File>)>>,
}
fn failure(_: jni::errors::Error) -> Error {
    Error::Io("Android document or activity unavailable".into())
}

impl Tree {
    pub(super) fn new(env: &mut JNIEnv, uri: &str) -> anyhow::Result<Arc<Self>> {
        let context = super::CONTEXT
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| anyhow::anyhow!("Android host not initialized"))?;
        let text = env.new_string(uri)?;
        let object = env
            .new_object(
                "org/crysirror/player/DocumentTree",
                "(Landroid/content/Context;Ljava/lang/String;)V",
                &[JValue::Object(context.as_obj()), JValue::Object(&text)],
            )
            .map_err(|e| {
                let _ = env.exception_clear();
                failure(e)
            })?;
        Ok(Arc::new(Self(Arc::new(Host {
            vm: env.get_java_vm()?,
            object: env.new_global_ref(object)?,
            files: Mutex::default(),
        }))))
    }

    fn call<T>(&self, f: impl FnOnce(&mut JNIEnv) -> jni::errors::Result<T>) -> Result<T> {
        let mut env = self.0.vm.attach_current_thread().map_err(failure)?;
        let result = env.with_local_frame(12, f);
        if result.is_err() {
            let _ = env.exception_clear();
        }
        result.map_err(failure)
    }
    fn file(&self, path: &str) -> Result<Arc<File>> {
        let mut cache = self
            .0
            .files
            .lock()
            .map_err(|_| Error::Invalid("Android file cache"))?;
        if let Some(index) = cache.iter().position(|(key, _)| key == path) {
            let entry = cache.remove(index).unwrap();
            let file = entry.1.clone();
            cache.push_front(entry);
            return Ok(file);
        }
        if cache.len() >= 16 {
            cache.pop_back();
        }
        let file = self
            .call(|env| {
                let arg = env.new_string(path)?;
                let fd = env
                    .call_method(
                        self.0.object.as_obj(),
                        "openFd",
                        "(Ljava/lang/String;)I",
                        &[JValue::Object(&arg)],
                    )?
                    .i()?;
                // SAFETY: DocumentTree transfers a fresh, owned, seekable descriptor
                // via ParcelFileDescriptor.detachFd exactly once on success.
                Ok((fd >= 0).then(|| unsafe { File::from_raw_fd(fd) }))
            })?
            .ok_or(Error::NotFound)?;
        let file = Arc::new(file);
        cache.push_front((path.into(), file.clone()));
        Ok(file)
    }
}

impl RemoteStorage for Tree {
    fn origin(&self) -> &str {
        "saf://selected/"
    }
    fn metadata(&self, path: &str) -> Result<Metadata> {
        let len = self.call(|env| {
            let arg = env.new_string(path)?;
            env.call_method(
                self.0.object.as_obj(),
                "size",
                "(Ljava/lang/String;)J",
                &[JValue::Object(&arg)],
            )?
            .j()
        })?;
        match len {
            -2 => Ok(Metadata {
                directory: true,
                len: 0,
            }),
            0.. => Ok(Metadata {
                directory: false,
                len: len as u64,
            }),
            _ => Err(Error::NotFound),
        }
    }
}
struct Reader {
    tree: Tree,
    path: String,
    len: u64,
}
impl AssetReader for Reader {
    fn len(&self) -> Result<u64> {
        Ok(self.len)
    }
    fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize> {
        let count = self.len.saturating_sub(offset).min(output.len() as u64) as usize;
        if count == 0 {
            return Ok(0);
        }
        self.tree
            .file(&self.path)?
            .read_at(&mut output[..count], offset)
            .map_err(|e| Error::Io(e.to_string()))
    }
}
impl VfsProvider for Tree {
    fn kind(&self) -> &'static str {
        "android-saf"
    }
    fn exists(&self, path: &str) -> bool {
        self.metadata(path).is_ok_and(|m| !m.directory)
    }
    fn list_dir(&self, path: &str) -> Result<Vec<String>> {
        let list = self
            .call(|env| {
                let arg = env.new_string(path)?;
                let result = env
                    .call_method(
                        self.0.object.as_obj(),
                        "names",
                        "(Ljava/lang/String;)Ljava/lang/String;",
                        &[JValue::Object(&arg)],
                    )?
                    .l()?;
                if result.is_null() {
                    return Ok(None);
                }
                let text = JString::from(result);
                Ok(Some(String::from(env.get_string(&text)?)))
            })?
            .ok_or(Error::NotFound)?;
        serde_json::from_str(&list).map_err(|_| Error::Invalid("Android folder listing"))
    }
    fn open(&self, path: &str) -> Result<Arc<dyn AssetReader>> {
        let m = self.metadata(path)?;
        if m.directory {
            return Err(Error::NotFound);
        }
        Ok(Arc::new(Reader {
            tree: self.clone(),
            path: path.into(),
            len: m.len,
        }))
    }
    fn read(&self, path: &str) -> Result<Vec<u8>> {
        let reader = self.open(path)?;
        let len = reader.len()?;
        if len > crysirror_core::limits::LARGE_ASSET_BYTES {
            return Err(Error::Limit("Android asset size"));
        }
        let mut out = vec![0; len as usize];
        let mut pos = 0;
        while pos < out.len() {
            let n = reader.read_at(pos as u64, &mut out[pos..])?;
            if n == 0 {
                return Err(Error::Io("short Android document read".into()));
            }
            pos += n;
        }
        Ok(out)
    }
}

struct Launch(Option<std::thread::JoinHandle<Result<()>>>);
impl DesktopRequestJob for Launch {
    fn poll(&mut self) -> Result<DesktopRequestState> {
        if self.0.as_ref().is_some_and(|job| !job.is_finished()) {
            return Ok(DesktopRequestState::Pending);
        }
        if let Some(job) = self.0.take() {
            job.join()
                .map_err(|_| Error::Io("Android activity launch failed".into()))??;
        }
        Ok(DesktopRequestState::Ready(DesktopResponse::Opened))
    }
}
impl DesktopProvider for Tree {
    fn begin(&self, _: ClientId, request: DesktopRequest) -> Result<Box<dyn DesktopRequestJob>> {
        request.validate()?;
        let DesktopRequest::OpenUrl { url } = request else {
            return Err(Error::Unsupported("Android desktop request"));
        };
        let tree = self.clone();
        let job = std::thread::Builder::new()
            .name("android-open-url".into())
            .spawn(move || {
                tree.call(|env| {
                    let text = env.new_string(url)?;
                    env.call_method(
                        tree.0.object.as_obj(),
                        "openUrl",
                        "(Ljava/lang/String;)V",
                        &[JValue::Object(&text)],
                    )?
                    .v()
                })
            })
            .map_err(|e| Error::Io(e.to_string()))?;
        Ok(Box::new(Launch(Some(job))))
    }
}
