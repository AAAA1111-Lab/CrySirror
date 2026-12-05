use super::*;
use crysirror_core::{
    image_processing::ImageProcessState,
    service::{EngineQuery, MediaPhase, MediaRequest},
};
pub(super) fn is_movie_path(path: &str) -> bool {
    [
        ".ogv", ".ogm", ".avi", ".mp4", ".webm", ".mpg", ".mpeg", ".wmv",
    ]
    .iter()
    .any(|ext| path.to_ascii_lowercase().ends_with(ext))
}
const BUNDLE_CACHE_BYTES: usize = 64 * 1024 * 1024;
const BLOB_CACHE_BYTES: usize = 32 * 1024 * 1024;
const IMAGE_CACHE_BYTES: usize = 64 * 1024 * 1024;
/// Full-screen art and movies stay transient; the cache is for the many
/// small UI/animation members that repeat across objects.
const IMAGE_CACHE_ENTRY_BYTES: usize = 4 * 1024 * 1024;
/// Decode image members concurrently instead of one member per rendered frame.
/// The shared image pool has at most six workers, so more requests only queue.
const MAX_IMAGE_DECODE_JOBS: usize = 6;
/// One worker decode started while an object's ABMP members are installed.
enum DecodeSlot {
    End,
    Empty,
    Decode,
}
pub(super) struct ImageBatchJob {
    object: String,
    /// Index into the object's image list (`member.slot`).
    slot: usize,
    /// Decoded-image cache key; `usize::MAX` marks a standalone image blob.
    cache_slot: usize,
    job: crysirror_core::image_processing::ImageJob,
}
fn bundle_bytes(bundle: &resources::Bundle) -> usize {
    bundle
        .images
        .iter()
        .chain(bundle.sounds.iter())
        .map(|member| {
            member.bytes.len() + member.nested.as_deref().map_or(0, bundle_bytes)
        })
        .sum()
}
impl QlieVm {
    fn remember_bundle(&mut self, path: &str, bundle: &resources::Bundle) {
        let bytes = bundle_bytes(bundle);
        if bytes > BUNDLE_CACHE_BYTES / 4 {
            return;
        }
        if let Some(old) = self.bundle_cache.remove(path) {
            self.bundle_cache_bytes = self.bundle_cache_bytes.saturating_sub(bundle_bytes(&old));
        }
        self.bundle_cache
            .insert(path.into(), Arc::new(bundle.clone()));
        self.bundle_cache_bytes += bytes;
        while self.bundle_cache_bytes > BUNDLE_CACHE_BYTES {
            let Some(key) = self.bundle_cache.keys().next().cloned() else {
                break;
            };
            if let Some(old) = self.bundle_cache.remove(&key) {
                self.bundle_cache_bytes = self.bundle_cache_bytes.saturating_sub(bundle_bytes(&old));
            }
        }
    }
    fn remember_blob(&mut self, path: &str, bytes: &Arc<[u8]>) {
        if bytes.len() > BLOB_CACHE_BYTES / 4 {
            return;
        }
        if let Some(old) = self.blob_cache.remove(path) {
            self.blob_cache_bytes = self.blob_cache_bytes.saturating_sub(old.len());
        }
        self.blob_cache.insert(path.into(), bytes.clone());
        self.blob_cache_bytes += bytes.len();
        while self.blob_cache_bytes > BLOB_CACHE_BYTES {
            let Some(key) = self.blob_cache.keys().next().cloned() else {
                break;
            };
            if let Some(old) = self.blob_cache.remove(&key) {
                self.blob_cache_bytes = self.blob_cache_bytes.saturating_sub(old.len());
            }
        }
    }
    fn remember_image(
        &mut self,
        path: &str,
        slot: usize,
        image: &Arc<dyn crysirror_core::image_processing::ImageResource>,
    ) {
        let bytes = image.size()[0] as usize * image.size()[1] as usize * 4;
        if bytes > IMAGE_CACHE_ENTRY_BYTES {
            return;
        }
        let key = (path.to_owned(), slot);
        if let Some(old) = self.image_cache.remove(&key) {
            self.image_cache_bytes = self.image_cache_bytes.saturating_sub(
                old.size()[0] as usize * old.size()[1] as usize * 4,
            );
        }
        self.image_cache.insert(key.clone(), image.clone());
        self.image_cache_bytes += bytes;
        // Refresh the eviction order without leaving stale duplicate entries.
        self.image_cache_order.retain(|existing| existing != &key);
        self.image_cache_order.push_back(key);
        while self.image_cache_bytes > IMAGE_CACHE_BYTES {
            let Some(key) = self.image_cache_order.pop_front() else {
                break;
            };
            if let Some(old) = self.image_cache.remove(&key) {
                self.image_cache_bytes = self.image_cache_bytes.saturating_sub(
                    old.size()[0] as usize * old.size()[1] as usize * 4,
                );
            }
        }
    }
    fn cached_image(
        &self,
        path: &str,
        slot: usize,
    ) -> Option<Arc<dyn crysirror_core::image_processing::ImageResource>> {
        self.image_cache.get(&(path.to_owned(), slot)).cloned()
    }
    pub(super) fn property_easing(
        &self,
        id: &str,
        key: &str,
    ) -> Result<crysirror_scene::layer::Easing> {
        let values = self.objects[id].properties.get(key);
        let mut mode = values
            .and_then(|v| v.first())
            .map(Value::integer)
            .transpose()?
            .unwrap_or(
                if matches!(self.objects[id].kind.as_str(), "cam" | "camex") {
                    1
                } else {
                    3
                },
            );
        let strength = values
            .and_then(|v| v.get(1))
            .map(Value::integer)
            .transpose()?
            .unwrap_or(100)
            .clamp(0, 200);
        if key == "fdm" {
            //6B89A0 stores a byte selector. Unsupported native fade modes,
            //including noisy6, normalize to Linear rather than failing.
            mode = i32::from(mode as u8);
            if !matches!(mode,1..=4|7..=8|12..=20) {
                mode = 1;
            }
        } else if matches!(self.objects[id].kind.as_str(), "cam" | "camex") {
            //6A7884 maps public script modes to camera6A6AD0's private
            //selector space. Modes with no mapping (including6) are Linear.
            //The remaining public names call the same shared curve kernels.
            if !matches!(mode, 0 | 1 | 3 | 4 | 7 | 8 | 12..=20) {
                mode = 1;
            }
        }
        animation::easing_with_strength(mode, strength)
    }
    /// Native synthetic GameThreadImage resources freeze the original game
    /// graphic into an engine Canvas; the presenter owns rasterization and
    /// asynchronous readback, just like any reusable engine image operation.
    pub(super) fn load_game_thread_image(
        &mut self,
        h: &mut dyn HostServices,
        id: &str,
        name: &str,
    ) -> Result<bool> {
        let native = name.to_ascii_lowercase();
        let (kind, priority) = native
            .rsplit_once(',')
            .context("QLIE game-thread capture priority")?;
        ensure!(
            matches!(kind, "$$$gamethreadimagez" | "$$$gamethreadimage"),
            "unsupported QLIE game-thread capture {name}"
        );
        let priority = priority
            .strip_suffix(".bmp")
            .context("QLIE game-thread capture extension")?;
        let priority = crate::expression::parse_integer(priority)
            .context("QLIE game-thread capture priority")?;
        if self
            .thread_image
            .as_ref()
            .is_some_and(|(owner, _, _)| owner != id)
        {
            let (old_owner, old_canvas, _) = self.thread_image.take().unwrap();
            if let Some(o) = self.objects.get_mut(&old_owner) {
                o.preparing = false;
            }
            self.submit(h, json!({"canvases":[{"op":"destroy","id":old_canvas}]}))?;
        }
        if self.thread_image.is_none() {
            let mut object = self
                .objects
                .remove(id)
                .context("QLIE game-thread image target absent")?;
            let mut generator = object.generator.take();
            if let Some(group) = &mut generator {
                group.retire_registration();
            }
            let mut message = object.message.take();
            if let Some(message) = &mut message {
                message.created = false;
                message.bound_parent = None;
            }
            self.free_visual(h, &object)?;
            object = Object {
                thread: object.thread,
                kind: object.kind,
                layer: object.layer,
                position: object.position,
                gain: object.gain,
                properties: object.properties,
                generator,
                message,
                ..Default::default()
            };
            object.asset = Some(name.into());
            object.preparing = true;
            let canvas = 0x12000000u32
                .checked_add(object.layer)
                .context("QLIE snapshot canvas ID")?;
            self.objects.insert(id.into(), object);
            let mut commands = vec![
                json!({"op":"create","id":canvas,"width":self.config.canvas[0],"height":self.config.canvas[1]}),
                json!({"op":"clear","id":canvas,"color":[0,0,0,255]}),
            ];
            // The pause root itself may be hidden. CopySubtree intentionally
            // excludes source-root visibility/placement while retaining all
            // child transforms, image leases and compositor state.
            commands.push(json!({"op":"copy_subtree","source":self.root_layer_for(ThreadKind::Game),"destination":canvas,"rect":[0,0,self.config.canvas[0],self.config.canvas[1]],"position":[0,0]}));
            let old_thread = self.host_thread;
            self.host_thread = ThreadKind::Game;
            let ready = self.capture_scene(
                h,
                commands,
                priority,
                capture::single_thread_capture(ThreadKind::Game),
            );
            self.host_thread = old_thread;
            if !ready? {
                return Ok(false);
            }
            self.thread_image = Some((
                id.into(),
                canvas,
                h.begin_canvas_image(self.client, canvas)?,
            ));
        }
        let (owner, canvas, job) = self.thread_image.as_mut().unwrap();
        ensure!(owner == id, "QLIE game-thread image continuation identity");
        let canvas = *canvas;
        match job.poll()? {
            ImageProcessState::Pending => Ok(false),
            ImageProcessState::Failed(error) => bail!("QLIE game-thread image capture: {error}"),
            ImageProcessState::Ready(image) => {
                self.next_image = self
                    .next_image
                    .checked_add(1)
                    .context("QLIE image ID exhausted")?;
                let image = h.publish_image_resource(self.client, self.next_image, image)?;
                let object = self.objects.get_mut(id).unwrap();
                object.images.push(Some(image));
                object.preparing = false;
                object.started = h.now_ms();
                self.thread_image = None;
                self.submit(h, json!({"canvases":[{"op":"destroy","id":canvas}]}))?;
                Ok(true)
            }
        }
    }
    pub(super) fn load_image(
        &mut self,
        h: &mut dyn HostServices,
        id: &str,
        path: &str,
    ) -> Result<bool> {
        if is_movie_path(path) {
            return self.load_video_image(h, id, path);
        }
        let continuing = self.objects[id].preparing
            && self.objects[id].asset.as_deref() == Some(path)
            && self.objects[id].media.is_none()
            && (self
                .load
                .as_ref()
                .is_some_and(|(expected, _)| expected == path)
                || self.image_batch.iter().any(|job| job.object == id));
        if !continuing {
            self.load = None;
            self.image_job = None;
            self.image_batch.clear();
            self.image_batch_cursor = 0;
            self.image_batch_owner = Some(id.into());
            self.image_batch_started = Some(h.now_ms());
            let mut old = self.objects.remove(id).unwrap();
            let mut generator = old.generator.take();
            if let Some(group) = &mut generator {
                group.retire_registration();
            }
            let layer = old.layer;
            let kind = old.kind.clone();
            let thread = old.thread;
            let position = old.position;
            let gain = old.gain;
            let props = old.properties.clone();
            let mut message = old.message.take();
            if let Some(message) = &mut message {
                message.created = false;
                message.bound_parent = None;
            }
            self.free_visual(h, &old)?;
            self.objects.insert(
                id.into(),
                Object {
                    thread,
                    kind,
                    layer,
                    position,
                    gain,
                    properties: props,
                    message,
                    generator,
                    preparing: true,
                    asset: Some(path.into()),
                    ..Default::default()
                },
            );
            // Reuse an already decoded archive or blob before touching storage:
            // a load reinstates objects that share one ABMP or image file.
            let cached = !path.starts_with("$$$");
            if cached && path.to_ascii_lowercase().ends_with(".b") {
                if let Some(bundle) = self.bundle_cache.get(path) {
                    self.objects.get_mut(id).unwrap().bundle = Some((**bundle).clone());
                }
            } else if cached {
                if let Some(bytes) = self.blob_cache.get(path) {
                    self.objects
                        .get_mut(id)
                        .unwrap()
                        .pending_blob = Some((path.into(), bytes.clone()));
                }
            }
            if self.objects[id].bundle.is_none() && self.objects[id].pending_blob.is_none() {
                let storage = h.storage(self.client)?;
                let source = path.to_owned();
                let client = self.client;
                self.load = Some((
                    path.into(),
                    self.pool
                        .spawn(move |cancel| resources::load(storage, client, &source, &cancel))?,
                ));
            }
        }
        ensure!(
            self.objects[id].asset.as_deref() == Some(path),
            "QLIE image continuation owner"
        );
        if let Some((expected, job)) = &mut self.load {
            ensure!(expected == path, "QLIE resource completion identity");
            let Some(loaded) = job.try_take()? else {
                return Ok(false);
            };
            self.load = None;
            match loaded {
                resources::Loaded::Blob(bytes) => {
                    if !path.starts_with("$$$") {
                        self.remember_blob(path, &bytes);
                    }
                    self.objects.get_mut(id).unwrap().pending_blob = Some((path.into(), bytes));
                }
                resources::Loaded::Bundle(bundle) => {
                    self.remember_bundle(path, &bundle);
                    self.objects.get_mut(id).unwrap().bundle = Some(bundle);
                }
            }
        }
        if self.image_batch_owner.as_deref() != Some(id) {
            // A batch that belongs to this object keeps its cursor; one left
            // by a superseded owner is already discarded by the restart above.
            if self.image_batch.is_empty() {
                self.image_batch_cursor = 0;
                self.image_batch_started = Some(h.now_ms());
            }
            self.image_batch_owner = Some(id.into());
        }
        let bundle_slots = self.objects[id].bundle.is_some();
        loop {
            // Publish every completed member before starting more work.
            let mut pending = Vec::new();
            for entry in std::mem::take(&mut self.image_batch) {
                let mut job = entry.job;
                match job.poll()? {
                    ImageProcessState::Pending => pending.push(ImageBatchJob {
                        object: entry.object,
                        slot: entry.slot,
                        cache_slot: entry.cache_slot,
                        job,
                    }),
                    ImageProcessState::Failed(e) => bail!("QLIE shared image decode: {e}"),
                    ImageProcessState::Ready(image) => {
                        if !self.objects.contains_key(id) {
                            continue;
                        }
                        self.next_image = self
                            .next_image
                            .checked_add(1)
                            .context("QLIE image id exhausted")?;
                        let published = h
                            .publish_image_resource(self.client, self.next_image, image.clone())?;
                        self.remember_image(path, entry.cache_slot, &image);
                        let o = self.objects.get_mut(id).unwrap();
                        if o.images.len() <= entry.slot {
                            o.images.resize(entry.slot + 1, None);
                        }
                        o.images[entry.slot] = Some(published);
                        if let Some(bundle) = &mut o.bundle {
                            bundle
                                .slot_mut(entry.slot)
                                .context("QLIE decoded image slot")?
                                .bytes = Arc::from([]);
                        } else {
                            o.pending_blob = None;
                        }
                    }
                }
            }
            self.image_batch = pending;
            // Fill up to the worker count with cache hits, empties or decodes.
            let mut opened = false;
            while self.image_batch.len() < MAX_IMAGE_DECODE_JOBS {
                let cursor = self.image_batch_cursor;
                let (kind, member) = {
                    let o = &self.objects[id];
                    match &o.bundle {
                        Some(bundle) => match bundle.slot(cursor) {
                            None => (DecodeSlot::End, None),
                            Some(member)
                                if member.nested.is_some()
                                    || member.model.is_some()
                                    || member.is_video() =>
                            {
                                (DecodeSlot::Empty, None)
                            }
                            Some(member) => (
                                DecodeSlot::Decode,
                                Some((member.name.clone(), member.bytes.clone())),
                            ),
                        },
                        None => match &o.pending_blob {
                            Some((_, bytes)) if cursor == 0 => {
                                (DecodeSlot::Decode, Some((path.to_owned(), bytes.clone())))
                            }
                            _ => (DecodeSlot::End, None),
                        },
                    }
                };
                match kind {
                    DecodeSlot::End => break,
                    DecodeSlot::Empty => {
                        let slot = self.image_batch_cursor;
                        let o = self.objects.get_mut(id).unwrap();
                        if o.images.len() <= slot {
                            o.images.resize(slot + 1, None);
                        }
                        o.images[slot] = None;
                        // Embedded movies/models/nested bundles are not image
                        // members: their payload stays on the bundle for the
                        // media/model paths. Zeroing it here made embedded
                        // title movies open as an empty encoded stream.
                        self.image_batch_cursor += 1;
                    }
                    DecodeSlot::Decode => {
                        let (name, bytes) = member.unwrap();
                        let slot = self.image_batch_cursor;
                        let cache_slot = if bundle_slots { slot } else { usize::MAX };
                        self.image_batch_cursor += 1;
                        if let Some(image) = self.cached_image(path, cache_slot) {
                            self.next_image = self
                                .next_image
                                .checked_add(1)
                                .context("QLIE image id exhausted")?;
                            let published =
                                h.publish_image_resource(self.client, self.next_image, image)?;
                            let o = self.objects.get_mut(id).unwrap();
                            if o.images.len() <= slot {
                                o.images.resize(slot + 1, None);
                            }
                            o.images[slot] = Some(published);
                            if let Some(bundle) = &mut o.bundle {
                                if let Some(member) = bundle.slot_mut(slot) {
                                    member.bytes = Arc::from([]);
                                }
                            } else {
                                o.pending_blob = None;
                            }
                            continue;
                        }
                        if bytes.is_empty() {
                            let o = self.objects.get_mut(id).unwrap();
                            if o.images.len() <= slot {
                                o.images.resize(slot + 1, None);
                            }
                            o.images[slot] = None;
                            if let Some(bundle) = &mut o.bundle {
                                if let Some(member) = bundle.slot_mut(slot) {
                                    member.bytes = Arc::from([]);
                                }
                            } else {
                                o.pending_blob = None;
                            }
                            continue;
                        }
                        let job = h
                            .image_metadata(self.client)?
                            .begin_encoded(&name, bytes)?;
                        self.image_batch.push(ImageBatchJob {
                            object: id.into(),
                            slot,
                            cache_slot,
                            job,
                        });
                        opened = true;
                    }
                }
            }
            // Nothing decodes and nothing is queued: every member is installed.
            if self.image_batch.is_empty() && !opened {
                let end = match &self.objects[id].bundle {
                    Some(bundle) => bundle.slot(self.image_batch_cursor).is_none(),
                    None => self.image_batch_cursor >= 1,
                };
                if end {
                    let now = h.now_ms();
                    if let Some(started) = self.image_batch_started.take() {
                        log::info!(
                            target: "crysirror_qlie::load_window",
                            "qlie-image-done id={id} path={path} slots={} ms={}",
                            self.image_batch_cursor,
                            now.saturating_sub(started)
                        );
                    }
                    let o = self.objects.get_mut(id).unwrap();
                    o.preparing = false;
                    o.started = now;
                    self.image_batch_owner = None;
                    self.image_batch_cursor = 0;
                    // `\l,""` retires the layer but keeps the stored alignment;
                    // the native percentage applies to the newly loaded extent.
                    self.apply_alignment(h, id)?;
                    return Ok(true);
                }
            }
            return Ok(false);
        }
    }
    fn load_video_image(&mut self, h: &mut dyn HostServices, id: &str, path: &str) -> Result<bool> {
        let continuing = self.objects[id].preparing
            && self.objects[id].asset.as_deref() == Some(path)
            && self.objects[id].media.is_some();
        if !continuing {
            self.load = None;
            self.image_job = None;
            let mut old = self.objects.remove(id).unwrap();
            let mut generator = old.generator.take();
            if let Some(group) = &mut generator {
                group.retire_registration();
            }
            let mut message = old.message.take();
            if let Some(message) = &mut message {
                message.created = false;
                message.bound_parent = None;
            }
            self.free_visual(h, &old)?;
            let media = (0..1024)
                .find(|n| !self.media_ids.contains(n))
                .context("QLIE media IDs exhausted")?;
            let image = h.media_request(
                self.client,
                MediaRequest::Play {
                    id: media,
                    asset: path.to_owned(),
                    looping: true,
                    audio: false,
                    gain: 1.,
                },
            )?;
            self.media_ids.insert(media);
            h.media_request(
                self.client,
                MediaRequest::SetClock {
                    id: media,
                    now_ms: 0,
                },
            )?;
            let mut properties = old.properties;
            properties.insert(
                "media_image".into(),
                vec![Value::Text(image.relative().into())],
            );
            self.objects.insert(
                id.into(),
                Object {
                    thread: old.thread,
                    kind: old.kind,
                    layer: old.layer,
                    position: old.position,
                    properties,
                    message,
                    generator,
                    asset: Some(path.into()),
                    media: Some(media),
                    preparing: true,
                    gain: old.gain,
                    ..Default::default()
                },
            );
        }
        let o = &self.objects[id];
        ensure!(
            o.asset.as_deref() == Some(path),
            "QLIE video-image continuation owner"
        );
        let info = h.media_info(
            self.client,
            o.media.context("QLIE video image media handle")?,
        )?;
        ensure!(
            info.phase != MediaPhase::Failed,
            "QLIE video-image decoder failed: {path}"
        );
        if info.size.is_none() || info.published_frames == 0 {
            return Ok(false);
        }
        let o = self.objects.get_mut(id).unwrap();
        o.preparing = false;
        o.started = h.now_ms();
        Ok(true)
    }
    /// A restore/rollback can retire a scene subtree while an object still
    /// reports `created`; deleting that object must not turn an already
    /// completed removal into a failed script instruction.
    pub(super) fn remove_layer_if_present(
        &mut self,
        h: &mut dyn HostServices,
        id: u32,
    ) -> Result<()> {
        let present = match h.query_engine(
            self.client,
            crysirror_core::service::EngineQuery::Layer(id),
        ) {
            Ok(bytes) => serde_json::from_slice::<serde_json::Value>(&bytes)
                .ok()
                .is_none_or(|spec| !spec.is_null()),
            Err(_) => true,
        };
        if present {
            self.submit(h, json!({"layers":[{"op":"remove","id":id}]}))?;
        }
        Ok(())
    }
    pub(super) fn free_visual(&mut self, h: &mut dyn HostServices, o: &Object) -> Result<()> {
        super::render::release_draw_images(h, self.client, o)?;
        if o.created {
            self.remove_layer_if_present(h, o.layer)?;
            if o.ui_registered {
                self.submit(h, json!({"ui":[{"op":"remove","id":o.layer}]}))?;
            }
        }
        if let Some(id) = o.media {
            // Standalone movie images own a decoder just like ABMP members.
            // A replacement retains frozen Canvas frame leases, not this live
            // decoder/queue. Retiring only embedded_media leaks each old movie.
            h.media_request(self.client, MediaRequest::Remove { id })?;
            self.media_ids.remove(&id);
        }
        for media in o.embedded_media.values() {
            h.media_request(self.client, MediaRequest::Remove { id: media.id })?;
            self.media_ids.remove(&media.id);
        }
        for ticket in o.audio_tickets.keys() {
            h.release_audio(self.client, *ticket)?;
        }
        for channel in &o.audio_channels {
            h.submit_audio(
                self.client,
                crysirror_core::service::AudioRequest::Stop {
                    channel: *channel,
                    fade_ms: 0.,
                },
            )?;
        }
        let mut released = BTreeSet::new();
        for image in o.images.iter().flatten().chain(o.originals.values()) {
            if !released.insert(image.path.relative()) {
                continue;
            }
            h.release_image_resource(self.client, image.path.relative())?;
        }
        Ok(())
    }
    pub(super) fn replace_image(
        &mut self,
        h: &mut dyn HostServices,
        id: &str,
        index: usize,
        path: &str,
    ) -> Result<bool> {
        ensure!(index < 256, "QLIE image replacement index");
        let requested = index;
        // `n` in `\li,n,path` is the slot number and may exceed the animation
        // bundle: the save screen binds four cop states to Button_Move.b, whose
        // bundle holds three. The object keeps one image per slot and grows the
        // array on demand below, so a member only decides what already exists.
        let index = if let Some(bundle) = &self.objects[id].bundle {
            match bundle.images.get(index) {
                Some(member) => member.slot,
                None => index,
            }
        } else {
            index
        };
        if path.is_empty() {
            let o = self.objects.get_mut(id).unwrap();
            let mut retired = BTreeMap::new();
            if let Some(image) = o.images.get_mut(index).and_then(Option::take) {
                retired.insert(image.path.relative().to_owned(), image);
            }
            if let Some(image) = o.originals.remove(&index) {
                retired.insert(image.path.relative().to_owned(), image);
            }
            o.properties
                .insert(format!("empty_slot/{index}"), vec![Value::Int(1)]);
            o.properties.remove(&format!("save/replace/{requested}"));
            for image in retired.into_values() {
                h.release_image_resource(self.client, image.path.relative())?;
            }
            return Ok(true);
        }
        // The caller tracks the requested slot (`\li,n` or `\l,...,slot`);
        // the bundle's physical member slot can differ from it.
        let job_key = format!("replace:{id}:{requested}:{path}");
        if self
            .image_job
            .as_ref()
            .is_some_and(|(k, _)| k != &job_key)
        {
            self.image_job = None;
        }
        if self.image_job.is_none() {
            if self
                .load
                .as_ref()
                .is_some_and(|(expected, _)| expected != path)
            {
                self.load = None;
            }
            if self.load.is_none() {
                let storage = h.storage(self.client)?;
                let client = self.client;
                let source = path.to_owned();
                let lower = path.to_ascii_lowercase();
                let task = if let Some(rest) = lower.strip_prefix("$$$saveimage,") {
                    // The save slot's JPEG thumbnail (6B6F78); absent -> empty.
                    let slot = rest
                        .strip_suffix(".bmp")
                        .context("QLIE save thumbnail resource name")?;
                    let slot = crate::program::canonical(&path[13..13 + slot.len()])?;
                    let key = self.save_key();
                    self.pool.spawn(move |cancel| {
                        let bytes = save_metadata::read_thumbnail(storage, &slot, key, &cancel)?
                            .unwrap_or_default();
                        Ok(resources::Loaded::Blob(bytes.into()))
                    })?
                } else {
                    ensure!(!path.starts_with("$$$"), "unsupported QLIE virtual image {path}");
                    self.pool
                        .spawn(move |cancel| resources::load(storage, client, &source, &cancel))?
                };
                self.load = Some((path.into(), task));
            }
            let (expected, job) = self.load.as_mut().unwrap();
            ensure!(expected == path, "QLIE replacement resource ownership");
            let Some(loaded) = job.try_take()? else {
                return Ok(false);
            };
            self.load = None;
            let resources::Loaded::Blob(bytes) = loaded else {
                bail!("QLIE nested animation replacement is not implemented")
            };
            if bytes.is_empty() {
                return self.replace_image(h, id, requested, "");
            }
            if is_movie_path(path) {
                // A movie in an ABMP slot is a kind-7 member: the shared media
                // decoder follows the slot's animation seek clock (render).
                let o = self.objects.get_mut(id).unwrap();
                let bundle = o
                    .bundle
                    .as_mut()
                    .context("QLIE movie replacement requires an animation slot")?;
                let member = bundle.slot_mut(index).context("QLIE movie replacement slot")?;
                member.metadata["kind"] = json!(7);
                member.bytes = bytes;
                if let Some(media) = o.embedded_media.remove(&index) {
                    h.media_request(self.client, MediaRequest::Remove { id: media.id })?;
                    self.media_ids.remove(&media.id);
                }
                if let Some(old) = o.images.get_mut(index).and_then(Option::take) {
                    h.release_image_resource(self.client, old.path.relative())?;
                }
                o.properties.remove(&format!("empty_slot/{index}"));
                o.properties.insert(
                    format!("save/replace/{requested}"),
                    vec![Value::Text(path.to_owned())],
                );
                return Ok(true);
            }
            self.image_job = Some((
                job_key,
                h.image_metadata(self.client)?.begin_encoded(path, bytes)?,
            ));
        }
        match self.image_job.as_mut().unwrap().1.poll()? {
            ImageProcessState::Pending => Ok(false),
            ImageProcessState::Failed(e) => bail!("QLIE replacement image: {e}"),
            ImageProcessState::Ready(image) => {
                self.next_image += 1;
                let published = h.publish_image_resource(self.client, self.next_image, image)?;
                let o = self.objects.get_mut(id).unwrap();
                o.properties.remove(&format!("empty_slot/{index}"));
                o.properties.insert(
                    format!("save/replace/{requested}"),
                    vec![Value::Text(path.to_owned())],
                );
                if let Some(original) = o.originals.remove(&index) {
                    if o.images
                        .get(index)
                        .and_then(|v| v.as_ref())
                        .is_none_or(|v| v.path != original.path)
                    {
                        h.release_image_resource(self.client, original.path.relative())?;
                    }
                }
                if o.images.len() <= index {
                    o.images.resize(index + 1, None);
                }
                if let Some(old) = o.images[index].replace(published) {
                    h.release_image_resource(self.client, old.path.relative())?;
                }
                self.image_job = None;
                Ok(true)
            }
        }
    }
    pub(super) fn put_parent(&mut self, h: &mut dyn HostServices, id: &str) -> Result<()> {
        let anchor = self.objects[id]
            .properties
            .get("anc")
            .and_then(|v| v.first())
            .map(Value::text)
            .filter(|a| a != id && self.objects.contains_key(a));
        let anchored = match anchor {
            Some(anchor) => Some(self.anchor_proxy(h, &anchor)?),
            None => None,
        };
        let o = &self.objects[id];
        let parent = if let Some(proxy) = anchored {
            proxy
        } else if o.kind == "eff" {
            self.root_layer_for(o.thread)
        } else {
            self.camera_parent(o.thread, o.position[2])
        };
        let layers = if o.created {
            let mut layers = vec![json!({"op":"set_parent","id":o.layer,"parent":parent}),json!({"op":"set_visible","id":o.layer,"visible":o.visible}),
                json!({"op":"set_order","id":o.layer,"order":[o.position[2],0]}),
                json!({"op":"set_paint","id":o.layer,"paint":{"kind":"group"}}),
                json!({"op":"set_depth","id":o.layer,"depth":null})];
            // Layer order is global: the message glyph run carries the
            // object priority it was created with, so follow later changes.
            if let Some(message) = o.message.as_ref().filter(|m| m.created) {
                layers.push(json!({"op":"set_order","id":message.layer,"order":[o.position[2],0]}));
            }
            json!(layers)
        } else {
            // Native leaf priorities add object/key values before global
            // queue sorting. This root owns geometry, never a painter fence.
            json!([{"op":"put","layer":{"id":o.layer,"parent":parent,"rect":[o.position[0],o.position[1],self.config.canvas[0],self.config.canvas[1]],"order":[o.position[2],0],"visible":o.visible,"paint":{"kind":"group"}}},{"op":"set_depth","id":o.layer,"depth":null}])
        };
        let visible = o.visible;
        let enabled = o.thread == self.input_thread() && !o.locked && self.input_mask_allows(o);
        let ui = if o.ui_registered {
            json!([
                {"op":"set_visible","id":o.layer,"visible":visible},
                {"op":"set_enabled","id":o.layer,"enabled":enabled}
            ])
        } else {
            json!([])
        };
        let fresh = !o.created;
        let batch = json!({"layers":layers,"ui":ui});
        self.submit(h, batch)?;
        let o = self.objects.get_mut(id).unwrap();
        o.created = true;
        if fresh {
            self.apply_alignment(h, id)?;
        }
        Ok(())
    }
    /// Stored `alg`/`alg2` percentages (+50 per alg unit) place the image's
    /// extent at the object position. Re-applied after every image load so a
    /// recreated layer keeps the alignment (BIMAN1 templates set
    /// `\alg,1,1` before the first background exists).
    pub(super) fn apply_alignment(&mut self, h: &mut dyn HostServices, id: &str) -> Result<()> {
        let o = &self.objects[id];
        let Some(alg) = o.properties.get("alg") else {
            return Ok(());
        };
        if !o.created {
            return Ok(());
        }
        let get = |i: usize| alg.get(i).and_then(|v| v.integer().ok()).unwrap_or(0) as f32;
        let (px, py) = (get(0), get(1));
        let size = o
            .bundle
            .as_ref()
            .map(|b| b.animation.size)
            .or_else(|| o.images.first().and_then(|v| v.as_ref()).map(|v| v.size))
            .unwrap_or(self.config.canvas);
        let layer: serde_json::Value =
            serde_json::from_slice(&h.query_engine(self.client, EngineQuery::Layer(o.layer))?)?;
        let mut transform = layer["transform"].clone();
        if !transform.is_object() {
            transform = json!({});
        }
        transform["object_anchor"] = json!(true);
        transform["texture_center_x"] = json!(size[0] as f32 * px / 100.);
        transform["texture_center_y"] = json!(size[1] as f32 * py / 100.);
        self.submit(h, json!({"layers":[{"op":"set_transform","id":o.layer,"transform":transform}]}))
    }
    /// 5D1644 multiplies an anchored object's matrix by its anchor's. A
    /// group proxy beside the anchor mirrors only that geometry, so the
    /// anchor's own visibility/opacity/paint are not inherited.
    pub(super) fn anchor_proxy(&mut self, h: &mut dyn HostServices, anchor: &str) -> Result<u32> {
        if let Some(proxy) = self.anchor_proxies.get(anchor) {
            return Ok(*proxy);
        }
        if !self.objects[anchor].created {
            self.put_parent(h, anchor)?;
        }
        let a = &self.objects[anchor];
        let proxy = 0x30000000u32
            .checked_add(a.layer)
            .context("QLIE anchor proxy identity")?;
        let parent = self.camera_parent(a.thread, a.position[2]);
        let [w, height] = self.config.canvas;
        self.submit(h, json!({"layers":[{"op":"put","layer":{"id":proxy,"parent":parent,"rect":[a.position[0],a.position[1],w,height],"order":[a.position[2],0],"paint":{"kind":"group"}}},{"op":"set_depth","id":proxy,"depth":null}]}))?;
        self.objects.get_mut(anchor).unwrap().anchor_parent = Some(parent);
        self.anchor_proxies.insert(anchor.into(), proxy);
        Ok(proxy)
    }
    /// Copy each anchor's sampled rect/transform to its proxy this frame.
    /// The parent edge is re-issued when the anchor's current camera differs
    /// from the one the proxy already sits in (single-valued camera
    /// authority, C30): a priority migration cannot leave it on a stale group.
    pub(super) fn update_anchor_proxies(&mut self, h: &mut dyn HostServices) -> Result<()> {
        let mut commands = Vec::new();
        for (anchor, proxy) in &self.anchor_proxies {
            // A retired anchor's proxy keeps its last sampled geometry.
            let Some(a) = self.objects.get(anchor).filter(|a| a.created) else {
                continue;
            };
            let (layer, thread, priority) = (a.layer, a.thread, a.position[2]);
            let Ok(bytes) = h.query_engine(self.client, EngineQuery::Layer(layer)) else {
                continue;
            };
            let spec: serde_json::Value = serde_json::from_slice(&bytes)?;
            if spec.is_null() {
                continue;
            }
            // Reattach to the anchor's current camera so a priority migration
            // cannot leave the proxy on a stale camera group (audit E3).
            let parent = self.camera_parent(thread, priority);
            let stored = self.objects.get(anchor).and_then(|o| o.anchor_parent);
            if super::save_state::anchor_needs_reattach(stored, parent) {
                commands.push(json!({"op":"set_parent","id":proxy,"parent":parent}));
                if let Some(o) = self.objects.get_mut(anchor) {
                    o.anchor_parent = Some(parent);
                }
            }
            commands.push(json!({"op":"set_rect","id":proxy,"rect":spec["rect"]}));
            if !spec["transform"].is_null() {
                commands.push(json!({"op":"set_transform","id":proxy,"transform":spec["transform"]}));
            }
        }
        if !commands.is_empty() {
            self.submit(h, json!({"layers":commands}))?;
        }
        Ok(())
    }
    pub(super) fn position(
        &mut self,
        h: &mut dyn HostServices,
        id: &str,
        duration: u64,
    ) -> Result<()> {
        self.position_repeated(h, id, duration, 0)
    }
    pub(super) fn position_repeated(
        &mut self,
        h: &mut dyn HostServices,
        id: &str,
        duration: u64,
        repeat: i32,
    ) -> Result<()> {
        if !self.objects[id].created {
            return self.put_parent(h, id);
        }
        self.put_parent(h, id)?;
        let o = &self.objects[id];
        let layer = o.layer;
        let [x, y, z] = o.position;
        if duration == 0 {
            self.cancel_native_position(h, id)?;
            self.submit(h,json!({"layers":[{"op":"set_rect","id":layer,"rect":[x,y,self.config.canvas[0],self.config.canvas[1]]},{"op":"set_order","id":layer,"order":[z,0]}]}))?;
        } else {
            let mode = self.objects[id]
                .properties
                .get("mm")
                .and_then(|v| v.first())
                .map(Value::integer)
                .transpose()?
                .unwrap_or(3);
            if mode == 6 {
                return self.begin_jitter_position(h, id, duration, repeat);
            }
            self.cancel_native_position(h, id)?;
            let easing = self.property_easing(id, "mm")?;
            self.submit(h,json!({"layers":[{"op":"begin_motion","id":layer,"track":{"property":"x","to":x,"duration":duration,"repeat":repeat,"easing":easing}},{"op":"begin_motion","id":layer,"track":{"property":"y","to":y,"duration":duration,"repeat":repeat,"easing":easing}}]}))?;
        }
        Ok(())
    }
    /// eff\\i: end every screen effect and hide the captured buffer.
    pub(super) fn effect_reset(&mut self, h: &mut dyn HostServices) -> Result<()> {
        let capture = self.capture_id(0);
        self.end_screen_effects(h)?;
        self.cancel_animated_transition(h)?;
        self.rule_fade = None;
        self.capture_waiting = false;
        self.effect_priority = 65535;
        if self.capture {
            self.submit(
                h,
                json!({"canvases":[{"op":"clear","id":capture,"color":[0,0,0,255]}],"layers":[{"op":"end_motion","id":capture},{"op":"set_filter","id":capture,"filter":null},{"op":"set_visible","id":capture,"visible":false}]}),
            )?;
        }
        Ok(())
    }
    pub(super) fn effect(
        &mut self,
        h: &mut dyn HostServices,
        m: &mut Machine,
        op: &str,
        a: &[Value],
    ) -> Result<bool> {
        let target = self
            .objects
            .get(&m.scope)
            .context("QLIE effect target absent")?
            .thread;
        if target != self.host_thread {
            ensure!(
                target == ThreadKind::Game && self.host_thread == ThreadKind::System,
                "QLIE effect source-thread context"
            );
            let mut game = self
                .suspended_host
                .take()
                .context("QLIE paused game graphic absent")?;
            game.exchange_graphic(self);
            self.host_thread = ThreadKind::Game;
            let result = self.effect_current(h, m, op, a);
            self.host_thread = ThreadKind::System;
            game.exchange_graphic(self);
            self.suspended_host = Some(game);
            return result;
        }
        self.effect_current(h, m, op, a)
    }
    fn effect_current(
        &mut self,
        h: &mut dyn HostServices,
        m: &mut Machine,
        op: &str,
        a: &[Value],
    ) -> Result<bool> {
        let capture = self.capture_id(0);
        let eff = Self::builtin("eff", self.host_thread);
        let root = self.root_layer_for(self.host_thread);
        let [w, height] = self.config.canvas;
        match op {
            "?c" => {
                ensure!(a.is_empty(), "QLIE capture-state query ABI");
                // Native 6DCBE8 ('?c'): ResultInt[0] is (+77 == 1),
                // ResultInt[1] is the retained capture/fade priority (+97).
                // A running fade is not an awaiting-capture state.
                m.result(0, Value::Int(i32::from(self.capture_waiting)));
                m.result(1, Value::Int(self.effect_priority));
            }
            "fdm" => {
                ensure!((1..=2).contains(&a.len()), "QLIE fade mode ABI");
                let mut mode = i32::from(a[0].integer()? as u8);
                if !matches!(mode,1..=4|7..=8|12..=20) {
                    mode = 1;
                }
                let strength = a
                    .get(1)
                    .map(Value::integer)
                    .transpose()?
                    .unwrap_or(100)
                    .clamp(0, 200);
                self.objects
                    .get_mut(&eff)
                    .context("QLIE effect state")?
                    .properties
                    .insert(op.into(), vec![Value::Int(mode), Value::Int(strength)]);
            }
            // mb (6BA0F4 +4C) makes 6B9010 request a full presenter redraw
            // each frame (568D70); vtn (+71) selects the effect sounds'
            // volume track. Both are kept; the engine always redraws.
            "dc" | "sc" | "v" | "fdp" | "pri" | "mb" | "vtn" => {
                // ImoGraphic keeps sound routing and the fade transform until
                // the next transition; setting these does not draw or play.
                self.objects
                    .get_mut(&eff)
                    .context("QLIE effect state")?
                    .properties
                    .insert(op.into(), a.to_vec());
            }
            // Queries of the stored effect state (6DCBE8): ?v +6D, ?dc +60,
            // ?sc, ?vtn +71, ?mb (1 when set, else 0), ?fdm mode/strength,
            // ?bg the background colour.
            "?v" | "?dc" | "?sc" | "?vtn" | "?mb" | "?bg" => {
                let key = &op[1..];
                let value = self
                    .objects
                    .get(&eff)
                    .and_then(|o| o.properties.get(key))
                    .and_then(|v| v.first())
                    .cloned();
                let value = match op {
                    "?mb" => Value::Int(i32::from(value.map(|v| v.integer()).transpose()?.unwrap_or(0) == 1)),
                    _ => value.unwrap_or(Value::Int(0)),
                };
                m.result(0, value);
            }
            "?fdm" => {
                let values = self.objects.get(&eff).and_then(|o| o.properties.get("fdm")).cloned().unwrap_or_default();
                m.result(0, values.first().cloned().unwrap_or(Value::Int(1)));
                m.result(1, values.get(1).cloned().unwrap_or(Value::Int(100)));
            }
            "bg" => {
                let c = a.first().context("QLIE background colour")?.integer()? as u32;
                if let Some(o) = self.objects.get_mut(&eff) {
                    o.properties.insert("bg".into(), vec![Value::Int(c as i32)]);
                }
                self.submit(h,json!({"layers":[{"op":"set_solid_color","id":root,"color":[(c>>16)&255,(c>>8)&255,c&255,255]}]}))?;
            }
            "c" => {
                ensure!(a.len() <= 1, "QLIE capture ABI");
                // BufferCapture (6B9DCC) retains the first pending capture.
                // Recapturing here loses the old scene before a deferred fade.
                if self.capture_waiting {
                    return Ok(true);
                }
                self.end_screen_effects(h)?;
                self.cancel_animated_transition(h)?;
                self.rule_fade = None;
                let create = if !self.capture {
                    vec![json!({"op":"create","id":capture,"width":w,"height":height})]
                } else {
                    vec![]
                };
                let mut commands = create;
                commands.push(json!({"op":"clear","id":capture,"color":[0,0,0,255]}));
                commands.push(json!({"op":"copy_subtree","source":root,"destination":capture,"rect":[0,0,w,height],"position":[0,0]}));
                let priority = a.first().map(Value::integer).transpose()?.unwrap_or(60000);
                if !self.capture_scene(
                    h,
                    commands,
                    priority,
                    capture::single_thread_capture(self.host_thread),
                )? {
                    return Ok(false);
                }
                // Native Draw6B9010 case1 presents the frozen old scene while
                // script/resource work prepares its replacement. Materialize
                // the public capture layer now, so an immediate eff\i and the
                // first rule-image fade have a real owned presentation too.
                self.submit(h,json!({"canvases":[{"op":"present_target","id":capture,"layer":capture,"parent":root,"order":priority}],"layers":[{"op":"end_motion","id":capture},{"op":"set_visible","id":capture,"visible":true},{"op":"set_filter","id":capture,"filter":null},{"op":"set_opacity","id":capture,"opacity":255}]}))?;
                self.capture = true;
                self.capture_waiting = true;
                self.effect_priority = priority;
            }
            "fdi" | "fdo" if a.first().map(Value::integer).transpose()? == Some(2) => {
                // 6DCBE8 mode 2: two 6B9AD8 blends. The first installs the
                // ARGB colour at once, the second fades it to alpha 0 (its
                // rgb kept) over the duration; +94 selects the blend mode.
                ensure!(a.len() >= 3, "QLIE colour transition ABI");
                let duration = a[1].integer()?.max(0) as u64;
                let colour = a[2].integer()? as u32;
                let mode = a.get(3).map(Value::integer).transpose()?.unwrap_or(0);
                ensure!((0..=6).contains(&mode), "QLIE colour transition blend {mode}");
                let priority = a.get(4).map(Value::integer).transpose()?.unwrap_or(60000);
                let easing = self.property_easing(&eff, "fdm")?;
                let flash = capture + 4;
                let rgb = [(colour >> 16) & 255, (colour >> 8) & 255, colour & 255, 255];
                let alpha = colour >> 24;
                // Case 8 fills with raster 3+mode. 55E8EC maps object
                // selectors 1->3, 0/2->4, 4->5, 5->7, 6->9; 538138 gives each
                // even raster its odd predecessor's operation.
                let selector = [1u8, 0, 4, 4, 5, 5, 6][mode as usize];
                let blend = super::animation::blend(selector);
                let mut commands = Vec::new();
                if std::mem::replace(&mut self.colour_flash, true) {
                    commands.push(json!({"op":"remove","id":flash}));
                }
                commands.push(json!({"op":"put","layer":{"id":flash,"parent":root,"rect":[0,0,w,height],"order":[priority,2],"opacity":alpha,"blend":blend,"paint":{"kind":"solid","color":rgb}}}));
                // fdo installs the rgb at alpha 0 and fades it in instead.
                let (from, to) = if op == "fdo" { (0, alpha) } else { (alpha, 0) };
                commands.push(json!({"op":"begin_motion","id":flash,"track":{"property":"opacity","from":from,"to":to,"duration":duration,"easing":easing}}));
                self.submit(h, json!({"layers":commands}))?;
                self.effect_priority = priority;
            }
            "fdi" if a.first().map(Value::integer).transpose()? == Some(4) => {
                // 6B8C98 / 6B9010 case 10: the capture stays opaque until
                // progress 111, fades out by 143, while the screen below the
                // effect priority is pixelated in cells of 2*min(p, 255-p).
                ensure!(self.capture, "QLIE fade requires captured scene");
                ensure!(a.len() >= 2, "QLIE mosaic transition ABI");
                let duration = a[1].integer()?.max(0) as u64;
                let priority = a.get(3).map(Value::integer).transpose()?.unwrap_or(60000);
                let easing = self.property_easing(&eff, "fdm")?;
                self.cancel_animated_transition(h)?;
                self.rule_fade = None;
                let clock = capture + 2;
                let backdrop = capture + 3;
                self.submit(h, json!({
                    "canvases":[{"op":"present_target","id":capture,"layer":capture,"parent":root,"order":priority}],
                    "layers":[
                        {"op":"end_motion","id":capture},
                        {"op":"set_visible","id":capture,"visible":true},
                        {"op":"set_filter","id":capture,"filter":null},
                        {"op":"set_opacity","id":capture,"opacity":255},
                        {"op":"put","layer":{"id":clock,"parent":root,"rect":[0,0,1,1],"visible":false,"paint":{"kind":"solid","color":[0,0,0,0]}}},
                        {"op":"begin_motion","id":clock,"track":{"property":"x","from":0,"to":255,"duration":duration,"easing":easing}},
                        {"op":"put","layer":{"id":backdrop,"parent":root,"rect":[0,0,w,height],"order":[priority,1],"paint":{"kind":"backdrop"}}}
                    ]}))?;
                self.mosaic = Some(priority);
                self.capture_waiting = false;
                self.effect_priority = priority;
            }
            // fdo modes other than 0..3 have no handler; a .b rule is ignored
            // by 6BA524.
            "fdo" if !matches!(a.first().map(Value::integer).transpose()?, Some(0 | 1 | 3))
                || a.get(2).map(Value::text).unwrap_or_default().to_ascii_lowercase().ends_with(".b") => {}
            // fdi/fdo (6B9A70/6B9AA4, 6B9BBC/6B9C70): fade-in reveals the
            // scene under the capture; fade-out (states 3/5) runs the same
            // progress backwards, bringing the capture back over the scene.
            "fdi" | "fdo" => {
                ensure!(self.capture, "QLIE fade requires captured scene");
                ensure!(a.len() >= 2, "QLIE fade ABI");
                let (from, to) = if op == "fdo" { (0, 255) } else { (255, 0) };
                ensure!(
                    matches!(a[0].integer()?, 0 | 1 | 3),
                    "QLIE transition mode {} requires its native effect mapping",
                    a[0].text()
                );
                let filename = a.get(2).map(Value::text).unwrap_or_default();
                let duration = a[1].integer()?.max(0) as u64;
                //6DCF18/6DD0E5 (and BIMAN5321BC) supply60000 when the
                //script omits priority. i32::MAX is not an infinity sentinel:
                //TABMP adds it in single precision before queue quantization,
                //where that invented default rounds beyond signed32-bit.
                let priority = a
                    .get(3)
                    .map(Value::integer)
                    .transpose()?
                    .unwrap_or(60000);
                let easing = self.property_easing(&eff, "fdm")?;
                if !filename.is_empty() {
                    let path = self.resolve(m, &filename)?;
                    if path.to_ascii_lowercase().ends_with(".b") {
                        let second = a.get(4).map(Value::integer).transpose()?.unwrap_or(-1) == 1;
                        return self
                            .animated_transition(h, &path, duration, priority, easing, second);
                    }
                }
                self.cancel_animated_transition(h)?;
                if filename.is_empty() {
                    self.rule_fade = None;
                    self.submit(h,json!({"canvases":[{"op":"present_target","id":capture,"layer":capture,"parent":root,"order":priority}],"layers":[{"op":"set_visible","id":capture,"visible":true},{"op":"set_filter","id":capture,"filter":null},{"op":"set_opacity","id":capture,"opacity":from},{"op":"begin_motion","id":capture,"track":{"property":"opacity","from":from,"to":to,"duration":duration,"easing":easing}}]}))?;
                } else {
                    let path = self.resolve(m, &filename)?;
                    if self.objects[&eff].asset.as_deref() != Some(&path)
                        || self.objects[&eff].preparing
                    {
                        // Preparation is worker-owned; the old transition is
                        // cancelled before its immutable rule lease is retired.
                        self.rule_fade = None;
                        if !self.load_image(h, &eff, &path)? {
                            return Ok(false);
                        }
                    }
                    let Some(rule) = self.prepare_rule(h, &eff, &path)? else {
                        return Ok(false);
                    };
                    let power = a
                        .get(4)
                        .map(Value::integer)
                        .transpose()?
                        .unwrap_or(-1)
                        .clamp(0, 255) as f32;
                    let clock = capture + 1;
                    let mut commands = vec![json!({"op":"end_motion","id":capture})];
                    if !self.effect_clock {
                        commands.push(json!({"op":"put","layer":{"id":clock,"parent":root,"rect":[0,0,1,1],"visible":false,"paint":{"kind":"solid","color":[0,0,0,0]}}}));
                    } else {
                        commands.push(json!({"op":"end_motion","id":clock}));
                    }
                    commands.push(json!({"op":"begin_motion","id":clock,"track":{"property":"x","from":from,"to":to,"duration":duration,"easing":easing}}));
                    commands.push(json!({"op":"set_visible","id":capture,"visible":true}));
                    commands.push(json!({"op":"set_opacity","id":capture,"opacity":255}));
                    commands.push(json!({"op":"set_filter","id":capture,"filter":{"mask":{"asset":rule,"channel":"red","offset":255.*(power+1.),"scale":-power,"preserve_source_alpha":true}}}));
                    self.submit(h,json!({"canvases":[{"op":"present_target","id":capture,"layer":capture,"parent":root,"order":priority}],"layers":commands}))?;
                    self.effect_clock = true;
                    self.rule_fade = Some((rule, power, op == "fdo"));
                }
                self.capture_waiting = false;
                self.effect_priority = priority;
            }
            "i" => self.effect_reset(h)?,
            _ => bail!("unsupported QLIE effect method \\{op}"),
        }
        Ok(true)
    }
    /// Drop a running mosaic and the colour-blend layer (eff\\c, eff\\i).
    fn end_screen_effects(&mut self, h: &mut dyn HostServices) -> Result<()> {
        let capture = self.capture_id(0);
        let mut commands = Vec::new();
        if std::mem::take(&mut self.colour_flash) {
            commands.push(json!({"op":"remove","id":capture + 4}));
        }
        if self.mosaic.take().is_some() {
            commands.push(json!({"op":"remove","id":capture + 3}));
            commands.push(json!({"op":"remove","id":capture + 2}));
        }
        if commands.is_empty() {
            return Ok(());
        }
        self.submit(h, json!({"layers":commands}))
    }
    /// Apply the loose image files bound by `\l,file,slot0,slot1,...` once the
    /// animation container has finished decoding its embedded parts. The image
    /// decode slot is shared, so wait until no other object is preparing.
    pub(super) fn update_slot_overrides(&mut self, h: &mut dyn HostServices) -> Result<()> {
        if !self.slot_overrides_dirty {
            return Ok(());
        }
        let pending: Vec<(String, Vec<(usize, String)>)> = self
            .objects
            .iter()
            .filter(|(_, object)| object.bundle.is_some() && !object.preparing)
            .filter_map(|(id, object)| {
                let slots = object
                    .properties
                    .iter()
                    .filter_map(|(key, value)| {
                        let slot = key.strip_prefix("load/slot/")?.parse::<usize>().ok()?;
                        let path = value.first().map(Value::text).unwrap_or_default();
                        (!path.is_empty()).then_some((slot, path))
                    })
                    .collect::<Vec<_>>();
                (!slots.is_empty()).then(|| (id.clone(), slots))
            })
            .collect();
        let Some((id, slots)) = pending.into_iter().next() else {
            self.slot_overrides_dirty = false;
            return Ok(());
        };
        let Some((slot, path)) = slots.into_iter().next() else {
            return Ok(());
        };
        // The one shared replacement job still has to be polled on later
        // frames. Only wait for jobs owned by another object/path; otherwise
        // the image_job below would never be polled again.
        let job_key = format!("replace:{id}:{slot}:{path}");
        let owns_job = self
            .image_job
            .as_ref()
            .is_some_and(|(key, _)| key == &job_key);
        let owns_load = self.load.as_ref().is_some_and(|(expected, _)| expected == &path);
        let other_busy = (self.image_job.is_some() && !owns_job)
            || (self.load.is_some() && !owns_load)
            || self.objects.values().any(|object| object.preparing);
        if other_busy {
            return Ok(());
        }
        if self.replace_image(h, &id, slot, &path)? {
            if let Some(object) = self.objects.get_mut(&id) {
                object.properties.remove(&format!("load/slot/{slot}"));
            }
        }
        Ok(())
    }
    pub(super) fn update_visuals(&mut self, h: &mut dyn HostServices) -> Result<()> {
        self.update_native_positions(h)?;
        self.update_anchor_proxies(h)?;
        let eff = Self::builtin("eff", self.host_thread);
        let capture = self.capture_id(0);
        let clock = self.capture_id(1);
        self.update_generators(h)?;
        if let Some(end) = self.animated_fade {
            let clock: serde_json::Value =
                serde_json::from_slice(&h.query_engine(self.client, EngineQuery::Layer(clock))?)?;
            let time = clock["rect"][0]
                .as_f64()
                .context("QLIE animated transition clock")?
                .max(0.) as u64;
            let o = self.objects.get_mut(&eff).unwrap();
            o.offset = time;
            o.started = h.now_ms();
            if time >= end {
                self.cancel_animated_transition(h)?;
            }
        }
        if self.mosaic.is_some() {
            let clock: serde_json::Value = serde_json::from_slice(
                &h.query_engine(self.client, EngineQuery::Layer(capture + 2))?,
            )?;
            let x = clock["rect"][0].as_f64().context("QLIE mosaic clock")?;
            let p = ((x + 0.5) as i32).clamp(0, 255);
            let alpha = (255 * (255 - p - 112) / 32).clamp(0, 255);
            let cell = 2 * p.min(255 - p);
            let [w, height] = self.config.canvas;
            let filter = if cell >= 2 {
                // 568CC0 pixelates square cells anchored at the screen origin.
                let cell = cell as f32;
                json!({"distortion":{"kind":"quantized","steps":[(w as f32 / cell).max(1.),(height as f32 / cell).max(1.)],"phase":[0.,0.]}})
            } else {
                serde_json::Value::Null
            };
            let mut commands = vec![
                json!({"op":"set_opacity","id":capture,"opacity":alpha}),
                json!({"op":"set_filter","id":capture + 3,"filter":filter}),
            ];
            if p >= 255 {
                commands.push(json!({"op":"remove","id":capture + 3}));
                commands.push(json!({"op":"remove","id":capture + 2}));
                commands.push(json!({"op":"set_visible","id":capture,"visible":false}));
                self.mosaic = None;
            }
            self.submit(h, json!({"layers":commands}))?;
        }
        if let Some((asset, power, fade_out)) = self.rule_fade.clone() {
            let clock: serde_json::Value =
                serde_json::from_slice(&h.query_engine(self.client, EngineQuery::Layer(clock))?)?;
            let alpha = clock["rect"][0]
                .as_f64()
                .context("QLIE transition clock sample")? as f32;
            // A fade-out keeps its final (fully covering) mask.
            if alpha <= 0. && !fade_out {
                self.submit(
                    h,
                    json!({"layers":[{"op":"set_visible","id":capture,"visible":false}]}),
                )?;
                self.rule_fade = None;
            } else {
                self.submit(h,json!({"layers":[{"op":"set_filter","id":capture,"filter":{"mask":{"asset":asset,"channel":"red","offset":alpha*(power+1.),"scale":-power,"preserve_source_alpha":true}}}]}))?;
            }
        }
        super::render::update(self, h).context("QLIE object presentation")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::{
        image_processing::{ImageJob, ImageProcess, ImageProcessState, RgbaImage},
        path::{Mount, VfsPath},
        service::{
            AudioRequest, ClientStorage, FileSystem, ImageMetadata, LogReceipt, MemoryAssetReader,
            StorageMetadata, UploadedImage,
        },
        Error, Result as CoreResult,
    };
    use std::sync::Mutex;

    struct MemStorage {
        files: Mutex<BTreeMap<String, Vec<u8>>>,
    }
    impl ClientStorage for MemStorage {
        fn read(&self, path: &VfsPath) -> CoreResult<Vec<u8>> {
            self.files
                .lock()
                .unwrap()
                .get(path.relative())
                .cloned()
                .ok_or(Error::NotFound)
        }
        fn open_asset(&self, path: &VfsPath) -> CoreResult<Arc<dyn crysirror_core::service::AssetReader>> {
            let bytes = self.read(path)?;
            Ok(Arc::new(MemoryAssetReader(bytes.into())))
        }
        fn write_atomic(&self, _: &VfsPath, _: &[u8]) -> CoreResult<()> {
            Err(Error::Unsupported("read-only test storage"))
        }
        fn remove(&self, _: &VfsPath) -> CoreResult<()> {
            Err(Error::Unsupported("read-only test storage"))
        }
        fn list(&self, _: Mount, _: &str) -> CoreResult<Vec<String>> {
            Ok(self.files.lock().unwrap().keys().cloned().collect())
        }
        fn metadata(&self, _: Mount, relative: &str) -> CoreResult<Option<StorageMetadata>> {
            let files = self.files.lock().unwrap();
            Ok(files.get(relative).map(|b| StorageMetadata {
                is_directory: false,
                size: Some(b.len() as u64),
                created_ms: None,
                modified_ms: None,
                accessed_ms: None,
            }))
        }
    }

    struct ReadyJob {
        client: ClientId,
        polls: u32,
    }
    impl ImageProcess for ReadyJob {
        fn poll(&mut self) -> CoreResult<ImageProcessState> {
            self.polls += 1;
            if self.polls == 1 {
                return Ok(ImageProcessState::Pending);
            }
            let img = RgbaImage::new(self.client, [1, 1], Arc::from([255u8, 255, 255, 255]))?;
            Ok(ImageProcessState::Ready(Arc::new(img)))
        }
    }

    struct StubImageMetadata {
        client: ClientId,
    }
    impl ImageMetadata for StubImageMetadata {
        fn size(&self, _asset: &str) -> CoreResult<[u32; 2]> {
            Ok([1, 1])
        }
        fn begin_encoded(&self, _name: &str, _bytes: Arc<[u8]>) -> CoreResult<ImageJob> {
            Ok(Box::new(ReadyJob {
                client: self.client,
                polls: 0,
            }))
        }
    }

    struct VisualTestHost {
        storage: Arc<MemStorage>,
    }
    impl FileSystem for VisualTestHost {
        fn read(&mut self, _: ClientId, _: &VfsPath) -> CoreResult<Vec<u8>> {
            Err(Error::NotFound)
        }
        fn write_atomic(&mut self, _: ClientId, _: &VfsPath, _: &[u8]) -> CoreResult<()> {
            Ok(())
        }
    }
    impl HostServices for VisualTestHost {
        fn now_ms(&self) -> u64 {
            100
        }
        fn submit(&mut self, _: ClientId, _: &[crysirror_core::state::Command]) -> CoreResult<()> {
            Ok(())
        }
        fn submit_audio(&mut self, _: ClientId, _: AudioRequest) -> CoreResult<()> {
            Ok(())
        }
        fn storage(&mut self, _: ClientId) -> CoreResult<Arc<dyn ClientStorage>> {
            Ok(self.storage.clone())
        }
        fn append_log(&mut self, client: ClientId, _: &str) -> CoreResult<LogReceipt> {
            Ok(LogReceipt {
                client,
                sequence: 1,
            })
        }
        fn image_metadata(&mut self, client: ClientId) -> CoreResult<Arc<dyn ImageMetadata>> {
            Ok(Arc::new(StubImageMetadata { client }))
        }
        fn publish_image_resource(
            &mut self,
            _: ClientId,
            id: u32,
            image: Arc<dyn crysirror_core::image_processing::ImageResource>,
        ) -> CoreResult<UploadedImage> {
            Ok(UploadedImage {
                path: VfsPath::new(Mount::Asset, &format!("published/{id}.rgba"))?,
                size: image.size(),
                opaque: image.opaque(),
            })
        }
        fn release_image_resource(&mut self, _: ClientId, _: &str) -> CoreResult<()> {
            Ok(())
        }
    }

    fn test_vm() -> QlieVm {
        QlieVm::new(
            ClientId(1),
            crate::adapter::Config {
                script: "startup.s".into(),
                canvas: [800, 600],
                assets: BTreeMap::from([("startup.s".into(), "startup.s".into())]),
                parameters: Vec::new(),
                executable: None,
                loose_overrides: Vec::new(),
                unlock_gallery_logs: false,
                overlay_pc_system_data: false,
            },
        )
        .unwrap()
    }

    #[test]
    fn load_image_supersedes_abandoned_preparing_owner() {
        let mut vm = test_vm();
        vm.objects.insert(
            "eff".into(),
            Object {
                thread: ThreadKind::Game,
                kind: "eff".into(),
                layer: 10,
                preparing: true,
                asset: Some("old.png".into()),
                ..Default::default()
            },
        );
        vm.load = Some((
            "old.png".into(),
            vm.pool
                .spawn(|_| Ok(resources::Loaded::Blob(Arc::from(b"stale".as_slice()))))
                .unwrap(),
        ));

        let mut host = VisualTestHost {
            storage: Arc::new(MemStorage {
                files: Mutex::new(BTreeMap::from([("new.png".into(), b"PNGDATA".to_vec())])),
            }),
        };

        // Must supersede the stale "old.png" preparation without failing on
        // "QLIE image continuation owner" and drive the new image to completion.
        while !vm.load_image(&mut host, "eff", "new.png").unwrap() {
            std::thread::yield_now();
        }
        let eff = &vm.objects["eff"];
        assert!(!eff.preparing);
        assert_eq!(eff.asset.as_deref(), Some("new.png"));
        assert_eq!(eff.images.len(), 1);
    }

    #[test]
    fn load_image_restarts_same_path_when_jobs_were_cleared() {
        let mut vm = test_vm();
        vm.objects.insert(
            "eff".into(),
            Object {
                thread: ThreadKind::Game,
                kind: "eff".into(),
                layer: 10,
                preparing: true,
                asset: Some("rule.png".into()),
                ..Default::default()
            },
        );
        assert!(vm.load.is_none());
        assert!(vm.image_job.is_none());

        let mut host = VisualTestHost {
            storage: Arc::new(MemStorage {
                files: Mutex::new(BTreeMap::from([("rule.png".into(), b"PNGDATA".to_vec())])),
            }),
        };

        // First call must restart loading rather than finishing with 0 images.
        let first = vm.load_image(&mut host, "eff", "rule.png").unwrap();
        assert!(!first);
        while !vm.load_image(&mut host, "eff", "rule.png").unwrap() {
            std::thread::yield_now();
        }
        let eff = &vm.objects["eff"];
        assert!(!eff.preparing);
        assert_eq!(eff.images.len(), 1);
    }

    #[test]
    fn embedded_video_bytes_survive_image_member_install() {
        let mut vm = test_vm();
        let bundle = resources::Bundle {
            id: usize::MAX,
            animation: super::super::animation::Animation {
                size: [1, 1],
                depth: 0,
                motions: Vec::new(),
                capture_both: false,
                external: [0.; 32],
                external_scale: [0.; 32],
                memo: String::new(),
            },
            images: vec![resources::Member {
                name: "movie".into(),
                bytes: Arc::from(b"IMOAVI\0\0payload".as_slice()),
                metadata: serde_json::json!({"kind": 7}),
                slot: 0,
                nested: None,
                model: None,
                scene_model: None,
            }],
            sounds: Vec::new(),
        };
        vm.bundle_cache
            .insert("title_video.b".into(), Arc::new(bundle));
        vm.objects.insert(
            "eff".into(),
            Object {
                thread: ThreadKind::Game,
                kind: "eff".into(),
                layer: 10,
                ..Default::default()
            },
        );
        let mut host = VisualTestHost {
            storage: Arc::new(MemStorage {
                files: Mutex::new(BTreeMap::new()),
            }),
        };
        // The cached bundle installs its video member as a null image slot;
        // the encoded stream must stay on the bundle for the media path.
        assert!(vm.load_image(&mut host, "eff", "title_video.b").unwrap());
        let member = vm.objects["eff"].bundle.as_ref().unwrap().slot(0).unwrap();
        assert!(member.is_video());
        assert!(member.bytes.starts_with(b"IMOAVI"));
    }
}
