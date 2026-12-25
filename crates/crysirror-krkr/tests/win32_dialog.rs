//! WIN32Dialog.messageBox on the engine's modal dialog (no game data): the
//! caller suspends until a button is chosen through engine input and gets
//! the Win32 result id.
use crysirror_core::service::{InputFrame, buttons};
use crysirror_runtime::{AdapterRegistry, Runtime};
use serde_json::json;

fn fixture(source: &str) -> (tempfile::TempDir, Runtime) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("assets")).unwrap();
    std::fs::write(dir.path().join("assets/startup.tjs"), source).unwrap();
    let project = serde_json::from_value(json!({"schema":2,"name":"dialog","content_revision":"1","canvas":[640,480],"assets":"assets","clients":[{"name":"native","adapter":"krkr","game":"synthetic-dialog","config":{"canvas":[640,480]}}]})).unwrap();
    let path = dir.path().join("project.json");
    std::fs::write(&path, serde_json::to_vec(&project).unwrap()).unwrap();
    let mut registry = AdapterRegistry::default();
    crysirror_krkr::register(&mut registry).unwrap();
    let runtime = Runtime::with_registry(project, &path, &dir.path().join("state"), registry).unwrap();
    (dir, runtime)
}
fn log(r: &Runtime) -> String {
    r.inspect()["sessions"][0]["native"]["log_tail"].to_string()
}
fn press(r: &mut Runtime, key: u64) {
    r.tick(16, InputFrame { buttons_pressed: key, buttons_down: key, ..Default::default() }).unwrap();
    r.tick(16, InputFrame::default()).unwrap();
}

#[test]
fn system_confirm_waits_inside_nested_startup_and_resumes_with_the_answer() {
    let (dir, mut r) = fixture(r#"
Scripts.execStorage("first-run.tjs");
Debug.message("startup finished");
"#);
    std::fs::write(dir.path().join("assets/first-run.tjs"), r#"
var declined = System.confirm("First question", "Startup");
var accepted = System.confirm("Second question");
if (declined !== 0 || accepted !== 1) throw "wrong confirmation result";
Debug.message("answers verified");
"#).unwrap();
    r.tick(0, InputFrame::default()).unwrap();
    let dialog = r.host.engine.ui.dialogs.get(1).expect("startup dialog");
    assert_eq!(dialog.title, "Startup");
    assert_eq!(dialog.message, "First question");
    assert_eq!(dialog.default, 0);
    assert!(!r.presentation_pending());
    assert!(!log(&r).contains("startup finished"));
    press(&mut r, buttons::ESCAPE);
    assert_eq!(r.host.engine.ui.dialogs.get(1).unwrap().message, "Second question");
    press(&mut r, buttons::LEFT);
    press(&mut r, buttons::ENTER);
    assert!(r.host.engine.ui.dialogs.is_empty());
    assert!(log(&r).contains("answers verified"), "{}", log(&r));
    assert!(log(&r).contains("startup finished"), "{}", log(&r));
}

#[test]
fn edit_template_dispatches_script_overrides_and_returns_text_only_on_ok() {
    let (_dir, mut r) = fixture(r#"
        Plugins.link("win32dialog.dll");
        class Edit extends WIN32Dialog {
            var answer, clicks=0;
            function Edit() {
                super.WIN32Dialog(null);
                var h=new WIN32Dialog.Header(); h.store(%["title"=>"test"]);
                var e=new WIN32Dialog.Items(); e.store(%["windowClass"=>129,"id"=>7]);
                var a=new WIN32Dialog.Items(); a.store(%["windowClass"=>128,"id"=>1,"title"=>"OK"]);
                var c=new WIN32Dialog.Items(); c.store(%["windowClass"=>128,"id"=>2,"title"=>"Cancel"]);
                makeTemplate(h,e,a,c);
            }
            function onInit(m,w,l) {
                setItemText(7,"old");
                sendItemMessage(7,0xb1,0,-1);
            }
            function onCommand(m,w,l) {
                clicks++;
                if (w==1) answer=getItemText(7);
                close(w);
            }
            function open() { var id=super.open();return id==1 ? answer : void; }
        }
        var d=new Edit();
        var accepted=d.open(), cancelled=d.open();
        if (accepted!=="备注" || cancelled!==void || d.clicks!=2) throw "dialog result";
        Debug.message("edit-template-verified");
    "#);
    r.tick(0, InputFrame::default()).unwrap();
    r.tick(16, InputFrame::default()).unwrap(); // publish onInit's initial text
    let field = r.host.engine.ui.focus.expect("editor focused");
    assert_eq!(r.host.engine.ui.get(field.owner, field.id).unwrap().text, "old");
    let input = serde_json::from_value(json!({"ui":[{"op":"insert_text","text":"备注"}]})).unwrap();
    r.host.engine.submit(crysirror_core::state::ClientId(field.owner), &input).unwrap();
    // 640x480 canvas: the dialog's OK button is in the lower right of the panel.
    let x = 552;
    let y = 304;
    r.tick(16, InputFrame { pointer_x:x,pointer_y:y,buttons_down:buttons::MOUSE_LEFT,buttons_pressed:buttons::MOUSE_LEFT,..Default::default() }).unwrap();
    r.tick(16, InputFrame {pointer_x:x,pointer_y:y,..Default::default()}).unwrap();
    for _ in 0..3 { r.tick(16,InputFrame::default()).unwrap(); }
    press(&mut r,buttons::ESCAPE);
    assert!(log(&r).contains("edit-template-verified"), "{}", log(&r));
}

#[test]
fn message_box_suspends_until_an_engine_dialog_button_is_chosen() {
    let (_dir, mut r) = fixture(
        r#"
Plugins.link("win32dialog.dll");
var a = WIN32Dialog.messageBox(null, "終了しますか？", "確認", WIN32Dialog.MB_YESNO | WIN32Dialog.MB_ICONQUESTION);
Debug.message("first " + a);
var b = WIN32Dialog.messageBox(null, "続けますか？", "", WIN32Dialog.MB_OKCANCEL);
Debug.message("second " + b);
"#,
    );
    r.tick(0, InputFrame::default()).unwrap();
    for _ in 0..3 {
        r.tick(16, InputFrame::default()).unwrap();
    }
    let dialog = r.host.engine.ui.dialogs.get(1).expect("dialog open").clone();
    assert!(!r.presentation_pending(), "the owner must be able to see and answer the modal");
    assert_eq!(dialog.title, "確認");
    assert_eq!(dialog.buttons.iter().map(|b| b.id).collect::<Vec<_>>(), [6, 7]);
    assert!(!log(&r).contains("first"));
    // YES/NO has no Cancel: Escape is ignored, as in Win32.
    press(&mut r, buttons::ESCAPE);
    assert!(r.host.engine.ui.dialogs.get(1).is_some());
    press(&mut r, buttons::RIGHT);
    press(&mut r, buttons::ENTER);
    for _ in 0..3 {
        r.tick(16, InputFrame::default()).unwrap();
    }
    assert!(log(&r).contains("first 7"), "{}", log(&r));
    // OK/CANCEL: Escape answers IDCANCEL.
    assert_eq!(r.host.engine.ui.dialogs.get(1).expect("second dialog").buttons.len(), 2);
    press(&mut r, buttons::ESCAPE);
    for _ in 0..3 {
        r.tick(16, InputFrame::default()).unwrap();
    }
    assert!(log(&r).contains("second 2"), "{}", log(&r));
    assert!(r.host.engine.ui.dialogs.is_empty());
}

#[test]
fn user_close_runs_on_close_query_and_closes_only_when_accepted() {
    let (_dir, mut r) = fixture(
        r#"
Plugins.link("win32dialog.dll");
class MainWin extends Window {
    var asked = 0;
    function MainWin() { super.Window(); }
    function onCloseQuery(canclose) {
        asked++;
        var a = WIN32Dialog.messageBox(this, "終了しますか？", "確認", WIN32Dialog.MB_YESNO);
        Debug.message("answer " + a);
        super.onCloseQuery(a == WIN32Dialog.IDYES);
    }
}
var w = new MainWin();
// A program close whose handler refuses does not close.
class Refuse extends Window {
    function Refuse() { super.Window(); }
    function onCloseQuery(canclose) { super.onCloseQuery(false); }
}
Debug.message("ready");
"#,
    );
    for _ in 0..3 {
        r.tick(16, InputFrame::default()).unwrap();
    }
    assert!(log(&r).contains("ready"), "{}", log(&r));
    assert!(r.request_close(), "the krkr game handles the close request");
    for _ in 0..3 {
        r.tick(16, InputFrame::default()).unwrap();
    }
    assert!(r.host.engine.ui.dialogs.get(1).is_some(), "close confirmation open");
    press(&mut r, buttons::RIGHT); // いいえ
    press(&mut r, buttons::ENTER);
    for _ in 0..3 {
        r.tick(16, InputFrame::default()).unwrap();
    }
    assert!(log(&r).contains("answer 7"), "{}", log(&r));
    assert!(!r.vm_sessions_halted(), "refused close keeps the game running");
    assert!(r.request_close());
    for _ in 0..3 {
        r.tick(16, InputFrame::default()).unwrap();
    }
    press(&mut r, buttons::ENTER); // はい (default)
    for _ in 0..4 {
        r.tick(16, InputFrame::default()).unwrap();
    }
    assert!(log(&r).contains("answer 6"), "{}", log(&r));
    assert!(r.vm_sessions_halted(), "accepted close halts the game");
}

#[test]
fn program_close_asks_on_close_query_synchronously() {
    let (_dir, mut r) = fixture(
        r#"
class Refuse extends Window {
    function Refuse() { super.Window(); }
    function onCloseQuery(canclose) { Debug.message("query " + canclose); super.onCloseQuery(false); }
}
var w = new Refuse();
w.close();
Debug.message("still running");
"#,
    );
    for _ in 0..3 {
        r.tick(16, InputFrame::default()).unwrap();
    }
    assert!(log(&r).contains("query 1") && log(&r).contains("still running"), "{}", log(&r));
    assert!(!r.vm_sessions_halted());
}

#[test]
fn compressed_avi_cancel_and_codec_choices_resume_with_boolean_results() {
    use crysirror_core::{
        path::{Mount, VfsPath},
        service::HostServices,
        state::ClientId,
    };
    for (choose_second, codec) in [(false, "mjpeg"), (true, "wmv3")] {
        let (_dir, mut r) = fixture(r#"
            Plugins.link("layerExAVI.dll");
            var w=new Window(),layer=new Layer(w,null);
            layer.setImageSize(32,16);
            if(layer.openCompressedAVI("savedata/cancel.avi",25)!==0) throw "cancel";
            if(layer.openCompressedAVI("savedata/chosen.avi",25)!==1) throw "choose";
            layer.fillRect(0,0,32,16,0xffff0000);
            layer.recordAVI(0);
            layer.recordAVI(0);
            layer.fillRect(0,0,32,16,0xff0000ff);
            layer.recordAVI(2);
            layer.closeAVI();
            if(!Storages.isExistentStorage("savedata/chosen.avi")) throw "write";
            Debug.message("avi-complete");
        "#);
        r.tick(0, InputFrame::default()).unwrap();
        assert_eq!(r.host.engine.ui.dialogs.get(1).unwrap().default, 1);
        press(&mut r, buttons::ESCAPE);
        if choose_second {
            press(&mut r, buttons::RIGHT);
        }
        press(&mut r, buttons::ENTER);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !log(&r).contains("avi-complete") {
            assert!(std::time::Instant::now() < deadline, "{}", log(&r));
            r.tick(1, InputFrame::default()).unwrap();
            std::thread::yield_now();
        }
        let storage = r.host.storage(ClientId(1)).unwrap();
        assert!(!storage.exists(&VfsPath::new(Mount::Save, "cancel.avi").unwrap()));
        let bytes = storage.read(&VfsPath::new(Mount::Save, "chosen.avi").unwrap()).unwrap();
        let mut movie = crysirror_video::avi::stream::Movie::open(std::io::Cursor::new(bytes)).unwrap();
        assert_eq!(movie.codec().unwrap(), codec);
        for (pts, channel) in [(0, 0), (80, 2)] {
            let f = movie.next_picture(|| false).unwrap().unwrap();
            assert_eq!(f.pts_ms, pts);
            assert!(f.rgba[channel] > 230);
        }
        assert!(movie.next_picture(|| false).unwrap().is_none());
    }
}

#[test]
fn template_with_multiple_fields_checks_choices_and_custom_ids() {
    let (_dir,mut r)=fixture(r#"
        Plugins.link("win32dialog.dll");
        class Form extends WIN32Dialog {
            function Form(){
                super.WIN32Dialog(null);
                var h=new WIN32Dialog.Header(); h.store(%["title"=>"Form","cx"=>200,"cy"=>140]);
                var a=new WIN32Dialog.Items(); a.store(%["windowClass"=>129,"id"=>10,"x"=>3,"y"=>1,"cx"=>80,"cy"=>16]);
                var b=new WIN32Dialog.Items(); b.store(%["windowClass"=>"EDIT","id"=>11,"x"=>3,"y"=>22,"cx"=>80,"cy"=>16,"style"=>32]);
                var c=new WIN32Dialog.Items(); c.store(%["windowClass"=>128,"id"=>12,"x"=>3,"y"=>46,"cx"=>80,"cy"=>16,"style"=>3]);
                var d=new WIN32Dialog.Items(); d.store(%["windowClass"=>133,"id"=>13,"x"=>3,"y"=>70,"cx"=>80,"cy"=>16]);
                makeTemplate(h,a,b,c,d);
            }
            function onInit(m,w,l){
                setItemText(10,"first"); setItemText(11,"second");
                sendItemMessage(12,0xf1,1,0);
                sendItemMessage(13,0x143,0,"slot");
                sendItemMessage(13,0x14e,0,0);
                if(getItemText(10)!="first" || getItemText(11)!="second" || !sendItemMessage(12,0xf0) || getItemText(13)!="slot") throw "form";
                close(42);
            }
        }
        var form=new Form();
        if(form.open()!=42) throw "form result";
        Debug.message("multi-form-ok");
    "#);
    for _ in 0..5 {r.tick(16,InputFrame::default()).unwrap();}
    assert!(log(&r).contains("multi-form-ok"));
}

#[test]
fn modeless_window_geometry_and_close_are_independent_of_main_window() {
    let (_dir, mut runtime) = fixture(
        r#"
        Plugins.link("windowEx.dll");
        var mainWin = new Window();
        mainWin.visible = true;
        var secondary = new Window();
        secondary.setInnerSize(120, 80);
        secondary.setPos(30, 45);
        secondary.borderStyle = 2;
        secondary.visible = true;
        if (secondary.left != 30 || secondary.top != 45) throw "position";
        if (secondary.ncHitTest(35, 50) != 1 || secondary.ncHitTest(40, 38) != 2)
            throw "client and caption";
        secondary.sendToBack();
        secondary.bringToFront();
        secondary.close();
        if (secondary.visible || !mainWin.visible) throw "secondary close";
        Debug.message("modeless-ok");
        "#,
    );
    runtime.tick(0, InputFrame::default()).unwrap();
    assert!(log(&runtime).contains("modeless-ok"), "{}", log(&runtime));
}
