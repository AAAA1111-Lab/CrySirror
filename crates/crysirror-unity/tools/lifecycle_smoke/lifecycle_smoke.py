#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Generate and run an offline, synthetic Mono standalone lifecycle probe."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import struct
import subprocess

SOURCE = Path(__file__).with_name("LifecycleSmoke.cs")
SCRIPT = "Assembly-CSharp.dll"
TITLE = "CrySirrorLifecycleSmoke"
EARLY_MAIN_DATA = ("5.0.4f1", "5.1.5f1", "5.2.5f1")
STOCK_MESH_FORMATS = {**dict.fromkeys((*EARLY_MAIN_DATA, "5.3.8f2", "5.4.6f3"), 15),
                     **dict.fromkeys(("5.5.6f1", "5.6.2f1", "5.6.7f1"), 17)}
EXPECTED = SOURCE.with_name("expected.txt").read_text(encoding="utf8").splitlines()


def i32(*values):
    return struct.pack("<" + "i" * len(values), *values)


def z(value):
    return value.encode() + b"\0"


def aligned(buf, alignment=4):
    return buf + bytes(-len(buf) % alignment)


def string(s):
    data = s.encode()
    return aligned(i32(len(data)) + data)


def strings(seq):
    return i32(len(seq)) + b"".join(map(string, seq))


def pptr(path):
    return struct.pack("<iq", 0, path)


def leaf(ty, name, size, align=False):
    return ty, name, size, align, False, ()


def vec(name, element):
    return "vector", name, -1, False, False, (
        ("Array", "Array", -1, False, True, (leaf("int", "size", 4), element)),)


def tree_blob(tree, version):
    nodes = bytearray()
    table = bytearray()
    offsets = {}

    def offset(s):
        if s not in offsets:
            offsets[s] = len(table)
            table.extend(z(s))
        return offsets[s]

    def visit(node, depth):
        ty, name, size, align, is_array, children = node
        stride = 32 if version >= 19 else 24
        nodes.extend(struct.pack("<hBBIIiiI", 1, depth, int(is_array), offset(ty),
                                 offset(name), size, len(nodes) // stride,
                                 0x4000 if align else 0))
        if stride == 32:
            nodes.extend(bytes(8))
        for child in children:
            visit(child, depth + 1)

    visit(tree, 0)
    return i32(len(nodes) // (32 if version >= 19 else 24), len(table)) + nodes + table


def structure(ty, name, *children):
    return ty, name, -1, False, False, children


def container(release, fmt, target, objects, *, type_trees=True):
    """Minimal little-endian player assets with embedded type trees."""
    assert fmt in (15, 16, 17, 19, 20, 21, 22)
    types = list(dict.fromkeys((cls, tree) for _, cls, tree, _ in objects))
    keys = [-1 - n if cls == 114 else cls for n, (cls, _) in enumerate(types)]
    if fmt == 15 and len(keys) != len(set(keys)):
        raise ValueError("format 15 requires one fixture layout per native class")
    meta = z(release) + i32(target) + bytes([type_trees]) + i32(len(types))
    for n, (cls, tree) in enumerate(types):
        meta += i32(keys[n] if fmt == 15 else cls)
        if fmt >= 16:
            meta += b"\0"
        if fmt >= 17:
            meta += struct.pack("<h", 0 if cls == 114 else -1)
        if cls == 114:
            meta += bytes.fromhex("c0e2516e0010437972536d6f6b650001")
        meta += bytes(16)
        if type_trees:
            meta += tree_blob(tree, fmt)
            if fmt >= 21:
                meta += i32(0)  # Type dependencies.
    meta += i32(len(objects))
    data = b""
    for path, cls, tree, payload in objects:
        data = aligned(data, 8)
        meta = aligned(meta) + struct.pack("<q", path)
        meta += struct.pack("<q" if fmt == 22 else "<I", len(data))
        index = types.index((cls, tree))
        meta += i32(len(payload), keys[index] if fmt == 15 else index)
        if fmt == 15:
            meta += struct.pack("<H", cls)
        if fmt < 17:
            meta += struct.pack("<hB", 0 if cls == 114 else -1, 0)
        data += payload
    meta += i32(0, 0)  # No external script pointers or external files.
    if fmt >= 20:
        meta += i32(0)  # No reference types.
    header_len = 48 if fmt == 22 else 20
    data_offset = (header_len + len(meta) + 15) & ~15
    length = data_offset + len(data)
    if fmt == 22:
        head = struct.pack(">4I4xI3Q", 0, 0, fmt, 0, len(meta), length, data_offset, 0)
    else:
        head = struct.pack(">4I4x", len(meta), length, fmt, data_offset)
    return head + meta + bytes(data_offset - len(head) - len(meta)) + data


def scene_objects(release, fmt, name, role):
    early_main = fmt == 15 and release in EARLY_MAIN_DATA
    path_start = (1 << 32) if early_main else 0
    go, tr, behavior, script = (path_start + i for i in (101, 102, 103, 104))
    def ptr(ty, name):
        return leaf("PPtr<" + ty + ">", name, 12)

    component = ptr("Component", "data")
    component_data = pptr(tr) + pptr(behavior)
    extra = []
    if fmt == 15:
        component = structure("pair", "data", leaf("int", "first", 4), ptr("Component", "second"))
        component_data = i32(4) + pptr(tr) + i32(114) + pptr(behavior)
    if early_main:
        camera_path = path_start + 105
        component_data += i32(20) + pptr(camera_path)
        color = (0, 0, 1, 1) if role == 1 else (0, 1, 0, 1)
        target_eye = release != "5.0.4f1"
        camera_tree = structure("Camera", "Base", ptr("GameObject", "m_GameObject"),
            leaf("bool", "m_Enabled", 1, True), leaf("int", "m_ClearFlags", 4),
            structure("ColorRGBA", "m_BackGroundColor", *(leaf("float", c, 4) for c in "rgba")),
            structure("Rectf", "m_NormalizedViewPortRect",
                      *(leaf("float", n, 4) for n in ("x", "y", "width", "height"))),
            *(leaf("float", n, 4) for n in ("near clip plane", "far clip plane", "field of view")),
            leaf("bool", "orthographic", 1, True), leaf("float", "orthographic size", 4),
            leaf("float", "m_Depth", 4),
            structure("BitField", "m_CullingMask", leaf("unsigned int", "m_Bits", 4)),
            leaf("int", "m_RenderingPath", 4), ptr("RenderTexture", "m_TargetTexture"),
            leaf("int", "m_TargetDisplay", 4),
            *([leaf("int", "m_TargetEye", 4)] if target_eye else []),
            leaf("bool", "m_HDR", 1), leaf("bool", "m_OcclusionCulling", 1, True),
            leaf("float", "m_StereoConvergence", 4), leaf("float", "m_StereoSeparation", 4),
            *([leaf("bool", "m_StereoMirrorMode", 1)] if target_eye else []))
        camera = pptr(go) + b"\1\0\0\0" + i32(2)
        camera += struct.pack("<11f", *color, 0, 0, 1, 1, .3, 1000, 60)
        camera += i32(0) + struct.pack("<2f", 5, 0) + i32(-1, -1) + pptr(0) + i32(0)
        if target_eye:
            camera += i32(3)
        camera += b"\0\1\0\0" + struct.pack("<2f", 10, .022)
        if target_eye:
            camera += b"\0"
        extra.append((camera_path, 20, camera_tree, camera))
    obj = structure("GameObject", "Base", vec("m_Component", component),
                    leaf("unsigned int", "m_Layer", 4), leaf("string", "m_Name", -1, True),
                    leaf("UInt16", "m_Tag", 2), leaf("bool", "m_IsActive", 1))
    transform = structure("Transform", "Base", ptr("GameObject", "m_GameObject"),
                          structure("Quaternionf", "m_LocalRotation",
                                    *(leaf("float", n, 4) for n in "xyzw")),
                          *(structure("Vector3f", n, *(leaf("float", v, 4) for v in "xyz"))
                            for n in ("m_LocalPosition", "m_LocalScale")),
                          vec("m_Children", ptr("Transform", "data")), ptr("Transform", "m_Father"))
    mono = structure("MonoBehaviour", "Base", ptr("GameObject", "m_GameObject"),
                     leaf("bool", "m_Enabled", 1, True), ptr("MonoScript", "m_Script"),
                     leaf("string", "m_Name", -1, True), leaf("int", "Role", 4))
    early_script_flag = (leaf("bool", "m_IsEditorScript", 1),) if fmt == 15 else ()
    mono_script = structure("MonoScript", "Base", leaf("string", "m_Name", -1, True),
                            leaf("int", "m_ExecutionOrder", 4),
                            structure("Hash128", "m_PropertiesHash",
                                      *(leaf("UInt32", str(i), 4) for i in range(4))),
                            *(leaf("string", n, -1, True)
                              for n in ("m_ClassName", "m_Namespace", "m_AssemblyName")),
                            *early_script_flag)
    return [
        (go, 1, obj, i32(2 + len(extra))+component_data+i32(0)+string(name)+b"\0\0\1"),
        (tr, 4, transform, pptr(go)+struct.pack("<10f", 0,0,0,1, 0,0,0, 1,1,1)+i32(0)+pptr(0)),
        (behavior, 114, mono, pptr(go)+b"\1\0\0\0"+pptr(script)+string("")+i32(role)),
        (script, 115, mono_script, string("LifecycleSmoke")+i32(0)+bytes(16)
                                    +string("LifecycleSmoke")+string("")+string(SCRIPT)
                                    +(b"\0" if early_script_flag else b"")),
    ] + extra


def make_scene(release, fmt, target, name, role, *, type_trees=True):
    return container(release, fmt, target, scene_objects(release, fmt, name, role), type_trees=type_trees)


def early_main_data_fields(release):
    first = release == "5.0.4f1"
    build_fields = i32(0) + bytes(16) + string(release) + string("")
    build_fields += i32(1, 115) + bytes(16) + i32(1) + bytes(32)
    if not first:
        build_fields += i32(1, 2)
    on_demand = release == "5.2.5f1"
    settings = bytes(4) + bytes(24 if first else 20 if on_demand else 16)
    settings += string("CrySirror tests") + string(TITLE)
    if first:
        settings += string("")
    settings += pptr(0) + bytes(8) + b"\1\0\0\0" + i32(320, 240)
    settings_tree = structure("PlayerSettings", "Base", leaf("bool", "AndroidProfiler", 1, True),
        leaf("int", "defaultScreenOrientation", 4), leaf("int", "targetDevice", 4),
        *([leaf("int", n, 4) for n in ("targetGlesGraphics", "targetIOSGraphics")] if first else []),
        leaf("int", "targetResolution", 4),
        *([leaf("bool", "useOnDemandResources", 1, True)] if on_demand else []),
        leaf("int", "accelerometerFrequency", 4),
        leaf("string", "companyName", -1, True), leaf("string", "productName", -1, True),
        *([leaf("string", "cloudProjectId", -1, True)] if first else []),
        leaf("PPtr<Texture2D>", "defaultCursor", 12),
        structure("Vector2f", "cursorHotspot", leaf("float", "x", 4), leaf("float", "y", 4)),
        leaf("bool", "m_ShowUnitySplashScreen", 1, True), leaf("int", "defaultScreenWidth", 4),
        leaf("int", "defaultScreenHeight", 4))
    text_path = (1 << 32) + 6
    resource = i32(1) + string("catalog/sentinel") + pptr(text_path) + i32(0)
    text = string("Sentinel") + string("early mainData catalogue") + string("")
    text_tree = structure("TextAsset", "Base", *(leaf("string", n, -1, True)
                                                  for n in ("m_Name", "m_Script", "m_PathName")))
    return build_fields, [
        (4, 129, settings_tree, settings),
        (5, 147, structure("ResourceManager", "Base"), resource),
        (text_path, 49, text_tree, text),
    ]


def build(root, managed, release, fmt, target, compiler, unload_by_index, *, source=SOURCE, defines=(), compile_refs=(), type_trees=True, stock_resources=None):
    if not re.fullmatch(r"(?:\d+\.){2}\d+[abfp]\d+", release):
        raise ValueError("use the exact original Managed release, e.g. 2019.4.9f1")
    if not (managed / "mscorlib.dll").is_file():
        raise ValueError("Managed must contain the same player's original mscorlib.dll")
    core = managed / "UnityEngine.CoreModule.dll"
    if not core.is_file():
        core = managed / "UnityEngine.dll"
    if not core.is_file():
        raise ValueError("Managed must contain the original UnityEngine/CoreModule DLL")
    if stock_resources is not None:
        if target != 19 or fmt != STOCK_MESH_FORMATS.get(release):
            raise ValueError("use one of the verified original Unity 5 Win64 stock resource profiles")
        source = SOURCE.with_name("Legacy5StockMesh.cs")
        if release in EARLY_MAIN_DATA:
            defines = (*defines, "CRYS_STOCK_MESH_EARLY_WINDING")

    extended_startup = source == SOURCE and fmt in (19, 20, 21)
    methods = ("Before", "After")
    if extended_startup:
        defines = (*defines, "CRYS_LIFECYCLE_2019_STARTUP")
        methods += ("Loaded", "Splash")
        if fmt in (20, 21):
            defines = (*defines, "CRYS_LIFECYCLE_2019_SUBSYSTEM")
            methods += ("Subsystem",)

    # Never overwrite an existing installation/scratch directory.
    root.mkdir()
    data = root / (TITLE + "_Data")
    libs = data / "Managed"
    libs.mkdir(parents=True)
    framework = sorted(p for p in managed.glob("*.dll")
                       if p.name.startswith("UnityEngine.") or p.name.startswith("System.")
                       or p.name in ("UnityEngine.dll", "mscorlib.dll", "System.dll",
                                     "Mono.Security.dll", "Mono.Posix.dll", "netstandard.dll"))
    dll_hashes = {}
    for p in framework:
        dest = libs / p.name
        shutil.copyfile(p, dest)
        dll_hashes[p.name] = hashlib.sha256(dest.read_bytes()).hexdigest()
    subprocess.run([compiler, "-nologo", "-nostdlib", "-target:library",
                    "-r:" + str(libs / "mscorlib.dll"), "-r:" + str(libs / core.name),
                    *(["-r:" + str(libs / "UnityEngine.UIModule.dll")] if core.name != "UnityEngine.dll" else []),
                    *(["-define:CRYS_LIFECYCLE_UNLOAD_BY_INDEX"] if unload_by_index else []),
                    *("-r:" + str(libs / name) for name in compile_refs),
                    *("-define:" + name for name in defines),
                    "-out:" + str(libs / SCRIPT), str(source)], check=True)

    # CrySirror's name-based standalone selector uses this sentinel; it's
    # not a native Unity executable and is never run.
    (root / (TITLE + ".exe")).write_bytes(b"synthetic scene marker only\n")
    (data / "app.info").write_text("CrySirror tests\n" + TITLE + "\n", encoding="utf8")
    if stock_resources is not None:
        (data / "Resources").mkdir()
        shutil.copyfile(stock_resources, data / "Resources/unity default resources")
    early_main = fmt == 15 and release in EARLY_MAIN_DATA
    managers = [(1, 141, structure("BuildSettings", "Base", vec("levels", leaf("string", "data", -1, True))),
                 strings(["Assets/First.unity", "Assets/Second.unity"]))]
    if fmt == 22:
        (data / "ScriptingAssemblies.json").write_text(json.dumps({"names": [SCRIPT], "types": [16]}))
        (data / "RuntimeInitializeOnLoads.json").write_text(json.dumps({"root": [
            dict(assemblyName="Assembly-CSharp", nameSpace="", className="LifecycleSmoke",
                 methodName=m, loadTypes=1-i) for i, m in enumerate(methods)]}))
    else:
        listed = (i32(1) + pptr((1 << 32) + 104) if early_main else i32(0)) + strings([SCRIPT])
        if not release.startswith("5."):
            listed += i32(1, 16)
        callbacks = strings(["Assembly-CSharp"]) + strings([""]) + i32(1, 0, 0)
        callbacks += string("LifecycleSmoke") + i32(len(methods), 0, 0) + i32(len(methods))
        callbacks += b"".join(i32(0)+string(m)+i32(0) for m in methods)
        if early_main and release != "5.2.5f1":
            callbacks += i32(0, 2, 1, 0)  # Unity empty; game in serialized order.
        else:
            callbacks += i32(0, 0, 1, 0, 1, 1)  # Unity empty; game before and after.
        if extended_startup:
            callbacks += i32(0, 1, 2, 0, 1, 3)  # Game assembly-loaded and splash callbacks.
            if fmt in (20, 21):
                callbacks += i32(0, 1, 4)  # Game subsystem-registration callback.
        elif fmt in (19, 20, 21):
            callbacks += i32(0, 0, 0, 0)  # Assembly-loaded and splash lists.
            if fmt in (20, 21):
                callbacks += i32(0, 0)  # Subsystem-registration lists.
        for path, cls, name, payload in [(2,116,"MonoManager",listed),
                                          (3,300,"RuntimeInitializeOnLoadManager",callbacks)]:
            managers.append((path, cls, structure(name, "Base"), payload))
    if early_main:
        build_fields, extra_managers = early_main_data_fields(release)
        path, cls, tree, payload = managers[0]
        managers[0] = (path, cls, tree, payload + build_fields)
        objects = managers + extra_managers + scene_objects(release, fmt, "First", 1)
        (data / "mainData").write_bytes(container(release, fmt, target, objects, type_trees=type_trees))
        (data / "level0").write_bytes(make_scene(release, fmt, target, "Second", 2, type_trees=type_trees))
        (data / "app.info").unlink()
    else:
        (data / "globalgamemanagers").write_bytes(container(release, fmt, target, managers, type_trees=type_trees))
        for i, name in enumerate(["First", "Second"]):
            (data / f"level{i}").write_bytes(make_scene(release, fmt, target, name, i+1, type_trees=type_trees))
    (root / "fixture-manifest.json").write_text(json.dumps(
        dict(version=release, target=target, format=fmt, type_trees=type_trees, backend="mono", origin="synthetic",
             unload_by_index=unload_by_index, framework_sha256=dll_hashes, fixture_csharp_sha256=hashlib.sha256(source.read_bytes()).hexdigest()),
        indent=2, sort_keys=True)+"\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--crysirror", type=Path, help="run the desktop player; omit to generate only")
    parser.add_argument("--managed", type=Path, required=True)
    parser.add_argument("--version", required=True)
    parser.add_argument("--format", type=int, choices=(15, 16, 17, 19, 20, 21, 22), required=True)
    parser.add_argument("--build-target", type=int, choices=(19, 24), required=True,
                        help="19=Windows64; 24=Linux64; same target as Managed")
    parser.add_argument("--mcs", default="mcs")
    parser.add_argument("--unload-by-index", action="store_true", help="exercise the original int overload")
    parser.add_argument("--stock-resources", type=Path, help="stage original Win64 Unity 5 resources for the stock Mesh test")
    parser.add_argument("--out", type=Path, required=True, help="new scratch directory, retained for inspection")
    args = parser.parse_args()
    root = args.out.resolve()
    if args.stock_resources is not None and args.crysirror is not None:
        parser.error("use the Rust stock Mesh test to inspect the host model submission")
    build(root, args.managed.resolve(), args.version, args.format, args.build_target, args.mcs,
          args.unload_by_index, stock_resources=args.stock_resources)
    if args.crysirror is None:
        print(f"Generated synthetic fixture at {root}")
        return 0
    # Stop after a bounded number of owner frames, with no audio device,
    # game installation, or captures.
    cmd = [str(args.crysirror.resolve()), "play", str(root / (TITLE + ".exe")),
           "--headless", "--no-audio", "--frames", "32", "--data-dir", str(root / "state")]
    with (root / "play.log").open("w") as log:
        result = subprocess.run(cmd, stdout=log, stderr=subprocess.STDOUT, timeout=30)
    prefs = list((root / "state").glob("**/crysirror-unity-playerprefs/*"))
    if len(prefs) == 1:
        if prefs[0].stat().st_size > 4096:
            raise ValueError("lifecycle preference exceeds byte budget")
        raw = prefs[0].read_bytes()
        if raw[:8] != b"CSUPREF1" or raw[8:23] != i32(5)+b"t\0r\0a\0c\0e\0\2":
            raise ValueError("unexpected lifecycle preference schema")
        units = struct.unpack_from("<I", raw, 23)[0]
        if len(raw) != 27 + units*2:
            raise ValueError("unexpected lifecycle preference length")
        actual = raw[27:].decode("utf-16-le").splitlines()
        (root / "markers.txt").write_text("\n".join(actual)+"\n")
    else:
        actual = []

    reports = [json.loads(line) for line in (root / "play.log").read_text(encoding="utf8").splitlines()
               if line.startswith('{"output"')]
    owner_frame = reports[-1].get("runtime", {}).get("frame") if reports else None
    startup = ["assemblies.loaded", "before.splash"] if args.format in (19, 20, 21) else []
    if args.format in (20, 21):
        startup.insert(0, "subsystem.registration")
    if result.returncode or owner_frame != 32 or actual != startup + EXPECTED:
        print(f"FAIL: exit={result.returncode}, owner_frame={owner_frame}, markers={actual!r}; see {root/'play.log'}")
        return 1
    print(f"PASS: {args.version} Mono format {args.format}, source target {args.build_target}; {len(actual)} ordered lifecycle markers")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
