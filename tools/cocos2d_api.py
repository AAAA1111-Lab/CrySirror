#!/usr/bin/env python3
"""Extract the scripting API of each cocos2d release from upstream sources.

A cocos2d "version" in CrySirror is the API its scripts can call. This tool
reads the binding definitions of one upstream tag from a git checkout and
writes the classes, their parents, methods and constants as JSON:

* cocos2d-x 0.x-2.x Lua: the tolua++ `.pkg` declarations (tools/tolua++).
* quick-cocos2d-x 2.x Lua: its generated tolua++ registrations and `.tolua`
  constant declarations.
* cocos2d-x 3.x-4.0 Lua: `tolua_cclass`/`tolua_function` registrations in
  the generated and manual binding sources, plus `cc.*` constants scripts.
* cocos2d-x 3.x JSB: `JS_FN` registrations and `JS_InitClass` parents.
* cocos2d-html5: `cc.X = cc.Y.extend({...})` class bodies.

Usage: cocos2d_api.py <repo> <tag> <lua-pkg|quick|lua-doc|lua|jsb|html5> > api.json
"""
import ast
import json
import re
import subprocess
import sys


def git(repo, *args):
    return subprocess.run(["git", "-C", repo, *args], check=True, capture_output=True).stdout


def files(repo, tag, pattern):
    names = git(repo, "ls-tree", "-r", "--name-only", tag).decode().splitlines()
    return [n for n in names if re.search(pattern, n)]


def read_all(repo, tag, names):
    """Blob contents in one `cat-file --batch` pass (partial clones fetch lazily)."""
    if not names:
        return {}
    request = "".join(f"{tag}:{n}\n" for n in names).encode()
    out = subprocess.run(["git", "-C", repo, "cat-file", "--batch"], input=request,
                         check=True, capture_output=True).stdout
    result, at = {}, 0
    for name in names:
        end = out.index(b"\n", at)
        header = out[at:end].split()
        at = end + 1
        if header[-1] == b"missing":
            continue
        size = int(header[2])
        result[name] = out[at:at + size].decode("utf-8", "replace")
        at += size + 1
    return result


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def add(classes, name, parent=None):
    entry = classes.setdefault(name, {"parents": [], "methods": [], "static": []})
    if parent and parent not in entry["parents"]:
        entry["parents"].append(parent)
    return entry


# ---- tolua++ .pkg (0.x-2.x) -------------------------------------------------

PKG_CLASS = re.compile(r"\b(?:class|struct)\s+(\w+)\s*(?::\s*([^{;]+))?\{")
PKG_METHOD = re.compile(r"(?:^|[;{}\n])\s*((?:static\s+)?)(?:virtual\s+)?(?:const\s+)?[\w:<>*&\s]*?\b(~?\w+)\s*\(([^()]*)\)\s*(?:const)?\s*(?:=\s*0)?\s*;")
PKG_DEFINE = re.compile(r"^[ \t]*#define[ \t]+([A-Za-z_]\w*)[ \t]+([^\n]*?)[ \t]*$", re.M)
PKG_ENUM = re.compile(r"\benum\s*\w*\s*\{([^}]*)\}", re.S)


def class_bodies(text):
    for m in PKG_CLASS.finditer(text):
        depth, i = 1, m.end()
        while i < len(text) and depth:
            depth += {"{": 1, "}": -1}.get(text[i], 0)
            i += 1
        yield m.group(1), m.group(2) or "", text[m.end():i - 1]


def define_value(raw):
    """A `#define` body as a number when it is a constant integer/float
    expression (`(1 << 3)`, `0x10`, `1.0f`); otherwise the text (an alias
    of another constant, resolved at load time)."""
    text = re.sub(r"(?<=[\d.])[fFuUlL]+\b", "", raw.strip())
    try:
        tree = ast.parse(text, mode="eval")
    except SyntaxError:
        return raw.strip()
    allowed = (ast.Expression, ast.BinOp, ast.UnaryOp, ast.Constant, ast.operator, ast.unaryop)
    if all(isinstance(n, allowed) for n in ast.walk(tree)) and not any(
            isinstance(n, ast.Constant) and not isinstance(n.value, (int, float)) for n in ast.walk(tree)):
        try:
            return eval(compile(tree, "<define>", "eval"), {"__builtins__": {}})
        except (ArithmeticError, ValueError, TypeError):
            pass
    return raw.strip()


def pkg_constants(constants, text):
    """`#define NAME value` and enum members of a tolua++ declaration
    (tolua++ binds every object-like `#define` as a constant)."""
    for m in PKG_DEFINE.finditer(text):
        constants[m.group(1)] = define_value(m.group(2))
    for m in PKG_ENUM.finditer(text):
        value = -1
        for item in m.group(1).split(","):
            item = item.strip()
            if not item:
                continue
            key, _, expr = item.partition("=")
            key = key.strip()
            if expr.strip():
                try:
                    value = int(expr.strip(), 0)
                except ValueError:
                    constants[key] = expr.strip()
                    continue
            else:
                value += 1
            constants[key] = value


def pkg_api(repo, tag):
    classes, constants = {}, {}
    names = files(repo, tag, r"tolua\+\+/.*\.pkg$")
    for name, raw in sorted(read_all(repo, tag, names).items()):
        text = strip_comments(raw)
        for cls, bases, body in class_bodies(text):
            parents = [b.split()[-1] for b in bases.split(",") if b.strip()]
            entry = add(classes, cls)
            for p in parents:
                if p not in entry["parents"]:
                    entry["parents"].append(p)
            nested = re.sub(r"\{[^{}]*\}", ";", body)
            for m in PKG_METHOD.finditer(nested):
                method = m.group(2)
                if method in (cls, "~" + cls) or method in ("if", "while", "for", "return"):
                    continue
                bucket = "static" if m.group(1).strip() else "methods"
                if method not in entry[bucket]:
                    entry[bucket].append(method)
        pkg_constants(constants, text)
    manual = files(repo, tag, r"scripting/lua/cocos2dx_support/.*manual.*\.cpp$")
    manual_extends(classes, read_all(repo, tag, manual).values())
    return classes, constants, names + manual


# ---- quick-cocos2d-x 2.x ----------------------------------------------------

def quick_api(repo, tag):
    """The fork's generated tolua++ registrations (`LuaCocos2d.cpp` and the
    `*_luabinding.cpp` of its extensions), its manual registrations, and the
    constant values of its `.tolua` declarations."""
    generated = [n for n in files(repo, tag, r"^lib/.*(cocos2dx_support/LuaCocos2d|luabinding/\w+_luabinding)\.cpp$")
                 if "-mini" not in n]
    classes = registered_lua(read_all(repo, tag, generated).values())
    manual = [n for n in files(repo, tag, r"^lib/cocos2d-x/scripting/lua/cocos2dx_support/.*\.cpp$") if n not in generated
              and "-mini" not in n]
    manual_extends(classes, read_all(repo, tag, manual).values())
    constants = {}
    pkgs = files(repo, tag, r"^lib/.*\.tolua$")
    for name, raw in sorted(read_all(repo, tag, pkgs).items()):
        pkg_constants(constants, strip_comments(raw))
    return classes, constants, generated + manual + pkgs


# ---- tolua registrations (3.x-4.0) ------------------------------------------

LUA_CLASS = re.compile(r'tolua_cclass\(\s*tolua_S\s*,\s*"(\w+)"\s*,\s*"([\w.]+)"\s*,\s*"([\w.]*)"')
LUA_CONST = re.compile(r'^\s*(cc(?:\.\w+)+)\s*=\s*([^\n]+?)\s*$', re.M)


def registered_lua(texts):
    classes = {}
    full = {}
    for text in texts:
        text = strip_comments(text)
        for m in LUA_CLASS.finditer(text):
            full[m.group(1)] = m.group(2)
            add(classes, m.group(2), m.group(3) or None)
        stack = []
        for m in re.finditer(r'tolua_beginmodule\(\s*tolua_S\s*,\s*(?:"(\w+)"|nullptr|NULL)\s*\)|tolua_endmodule\(\s*tolua_S\s*\)|tolua_function\(\s*tolua_S\s*,\s*"(\w+)"', text):
            token = m.group(0)
            if token.startswith("tolua_beginmodule"):
                stack.append(m.group(1) or "")
            elif token.startswith("tolua_endmodule"):
                if stack:
                    stack.pop()
            elif stack and stack[-1]:
                owner = full.get(stack[-1], ".".join([s for s in stack if s] or ["_G"]))
                entry = add(classes, owner)
                if m.group(2) not in entry["methods"]:
                    entry["methods"].append(m.group(2))
    return classes


EXTEND = re.compile(r'lua_pushstring\(\s*tolua_S\s*,\s*"([\w.]+)"\s*\)\s*;\s*lua_rawget\(\s*tolua_S\s*,\s*LUA_REGISTRYINDEX\s*\)'
                    r'|lua_pushstring\(\s*tolua_S\s*,\s*"(\w+)"\s*\)\s*;\s*lua_pushcfunction\('
                    r'|tolua_function\(\s*tolua_S\s*,\s*"(\w+)"')


def manual_extends(classes, texts):
    """Manual extensions (`extendNode`, ...): the class table is fetched
    from the registry and functions are stored into it with
    `lua_pushstring` + `lua_pushcfunction` or `tolua_function`."""
    for text in texts:
        text = strip_comments(text)
        current = None
        for m in EXTEND.finditer(text):
            if m.group(1):
                # 3.x registry names are dotted (`cc.Node`); 2.x use the C++
                # class name (`CCNode`).
                current = m.group(1) if ("." in m.group(1) or m.group(1)[:1].isupper()) else None
            elif current:
                name = m.group(2) or m.group(3)
                entry = add(classes, current)
                if name not in entry["methods"]:
                    entry["methods"].append(name)


def lua_api(repo, tag):
    names = files(repo, tag, r"cocos/scripting/lua-bindings/(auto|manual)/.*\.(cpp|hpp|h)$")
    texts = read_all(repo, tag, names)
    classes = registered_lua(texts.values())
    manual_extends(classes, [t for n, t in texts.items() if "/manual/" in n])
    constants = {}
    scripts = files(repo, tag, r"cocos/scripting/lua-bindings/script/.*Constants\.lua$")
    for name, text in sorted(read_all(repo, tag, scripts).items()):
        for m in LUA_CONST.finditer(text):
            constants[m.group(1)] = m.group(2)
    return classes, constants, names + scripts


def lua_doc_api(repo, tag):
    """3.0-3.6: the generated LDoc API files; `*_auto_api.lua` maps each
    module to its namespace (`@field [parent=#cc] Sprite#Sprite`)."""
    names = files(repo, tag, r"cocos/scripting/lua-bindings/auto/api/[^/]*\.lua$")
    texts = read_all(repo, tag, names)
    namespace = {}
    for name, text in texts.items():
        if name.endswith("_auto_api.lua"):
            for m in re.finditer(r"@field \[parent=#(\w+)\] (\w+)#\w+ \w+ preloaded module", text):
                namespace[m.group(2)] = m.group(1)
    classes = {}
    for name, text in sorted(texts.items()):
        if name.endswith("_auto_api.lua"):
            continue
        module = re.search(r"-- @module (\w+)", text)
        if not module:
            continue
        mod = module.group(1)
        full = f"{namespace.get(mod, 'cc')}.{mod}"
        entry = add(classes, full)
        extend = re.search(r"-- @extend ([\w,]+)", text)
        if extend:
            for parent in extend.group(1).split(","):
                entry["parents"].append(f"{namespace.get(parent, 'cc')}.{parent}")
        for m in re.finditer(r"-- @function \[parent=#\w+\] (\w+)", text):
            if m.group(1) not in entry["methods"]:
                entry["methods"].append(m.group(1))
    manual = files(repo, tag, r"cocos/scripting/lua-bindings/manual/.*\.cpp$")
    manual_extends(classes, read_all(repo, tag, manual).values())
    names = names + manual
    constants = {}
    scripts = files(repo, tag, r"cocos/scripting/lua-bindings/script/.*Constants\.lua$")
    for name, text in sorted(read_all(repo, tag, scripts).items()):
        for m in LUA_CONST.finditer(text):
            constants[m.group(1)] = m.group(2)
    return classes, constants, names + scripts


# ---- JSB registrations (3.x) -------------------------------------------------

JS_PROTO = re.compile(r'jsb_(\w+)_class->name\s*=\s*"(\w+)"')
JS_FN = re.compile(r'JS_FN\(\s*"(\w+)"')


MANUAL_TARGET = re.compile(
    r'\b(?P<setvar>\w+)\.set\(\s*jsb_(?P<setproto>\w+)_prototype\s*\)'
    r'|JS::RootedObject\s+(?P<rootvar>\w+)\(\s*cx\s*,\s*jsb_(?P<rootproto>\w+)_prototype\s*\)'
    r'|JS_GetProperty\(\s*cx\s*,\s*(?P<getns>\w+)\s*,\s*"(?P<getcls>\w+)"\s*,\s*&(?P<getval>\w+)\s*\)\s*;\s*(?P<getvar>\w+)\s*(?:=|\.set\()\s*(?P=getval)\.toObjectOrNull\(\)'
    r'|(?P<anonvar>\w+)\s*=\s*JSVAL_TO_OBJECT\(\s*anonEvaluate\(\s*cx\s*,\s*\w+\s*,\s*"\(function \(\) \{ return (?P<anoncls>[\w.]+); \}\)\(\)"\s*\)\s*\)'
    r'|get_or_create_js_obj\(\s*cx\s*,\s*\w+\s*,\s*"(?P<nsname>\w+)"\s*,\s*&(?P<nsvar>\w+)\s*\)'
    r'|create_js_root_obj\(\s*cx\s*,\s*\w+\s*,\s*"(?P<rootns>\w+)"\s*,\s*&(?P<rootnsvar>\w+)\s*\)'
    r'|JS_DefineFunction\(\s*cx\s*,\s*(?:JS::RootedObject\(\s*cx\s*,\s*)?(?P<fnvar>\w+)\)?\s*,\s*"(?P<fn>\w+)"')


def manual_jsb(classes, text, protos):
    """Manual registrations: a target (a class prototype, a class
    constructor or a namespace) is chosen, then `JS_DefineFunction` adds
    functions to it, in source order."""
    targets = {}
    for m in MANUAL_TARGET.finditer(text):
        g = m.groupdict()
        if g["setvar"] or g["rootvar"]:
            var, proto = (g["setvar"], g["setproto"]) if g["setvar"] else (g["rootvar"], g["rootproto"])
            if proto in protos:
                targets[var] = ("methods", protos[proto])
        elif g["getvar"]:
            if g["getns"] in targets and targets[g["getns"]][0] == "ns":
                targets[g["getvar"]] = ("static", targets[g["getns"]][1] + "." + g["getcls"])
        elif g["anonvar"]:
            targets[g["anonvar"]] = ("static", g["anoncls"])
        elif g["nsvar"] or g["rootnsvar"]:
            targets[g["nsvar"] or g["rootnsvar"]] = ("ns", g["nsname"] or g["rootns"])
        elif g["fnvar"]:
            var, fn = g["fnvar"], g["fn"]
            if var.startswith("jsb_") and var.endswith("_prototype") and var[4:-10] in protos:
                target = ("methods", protos[var[4:-10]])
            else:
                target = targets.get(var)
            if not target:
                continue
            bucket, cls = target
            if bucket == "ns":
                # Namespace functions (`cc.log`, ...): the namespace's statics.
                bucket = "static"
            entry = add(classes, cls)
            if fn not in entry[bucket]:
                entry[bucket].append(fn)


def chipmunk_jsb(classes, texts):
    """The chipmunk binding (`generate_js_bindings.py -c chipmunk_jsb.ini`):
    `JSB_cpX_createClass(cx, chipmunk, "Name")` names the `cp.Name` class,
    its `JS_InitClass` the parent `JSB_cpY_object`, its `JS_FN` specs the
    methods and statics; `JS_DefineFunction(cx, chipmunk, "f")` adds `cp.f`."""
    text = "\n".join(strip_comments(t) for t in texts)
    names = dict(re.findall(r'JSB_cp(\w+)_createClass\(\s*cx\s*,\s*\w+\s*,\s*"(\w+)"\s*\)', text))
    if not names:
        return
    for m in re.finditer(r'void\s+JSB_cp(\w+)_createClass\s*\(', text):
        key = m.group(1)
        if key not in names:
            continue
        body = text[m.end():]
        end = re.search(r'\nvoid\s+JSB_|\nbool\s+JSB_', body)
        body = body[:end.start()] if end else body
        entry = add(classes, "cp." + names[key])
        parent = re.search(r'JS_InitClass\(\s*cx\s*,\s*\w+\s*,\s*(?:JS::RootedObject\(\s*cx\s*,\s*)?JSB_cp(\w+)_object', body)
        if parent and parent.group(1) in names and "cp." + names[parent.group(1)] not in entry["parents"]:
            entry["parents"].append("cp." + names[parent.group(1)])
        for spec, specbody in re.findall(r"static JSFunctionSpec (\w+)\[\]\s*=\s*\{(.*?)\};", body, re.S):
            bucket = "static" if spec.startswith("st_") else "methods"
            for f in JS_FN.finditer(specbody):
                if f.group(1) not in entry[bucket]:
                    entry[bucket].append(f.group(1))
    ns = add(classes, "cp")
    for f in re.findall(r'JS_DefineFunction\(\s*cx\s*,\s*chipmunk\s*,\s*"(\w+)"', text):
        if f not in ns["static"]:
            ns["static"].append(f)


def jsb_api(repo, tag):
    names = files(repo, tag, r"js-bindings/(bindings/)?(auto|manual)/.*\.cpp$")
    # manual/chipmunk/ through 3.3, generated files in auto/ from 3.4.
    chipmunk = files(repo, tag, r"js-bindings/.*/js_bindings_chipmunk[^/]*\.(cpp|h)$")
    classes = {}
    texts = {name: strip_comments(raw) for name, raw in sorted(read_all(repo, tag, names).items())}
    # Prototype variable → script class, over every file.
    all_protos = {}
    for name, text in texts.items():
        # The namespace: `get_or_create_js_obj(cx, obj, "cc", ...)` (3.1+)
        # or `JS_GetProperty(cx, obj, "cc", &nsval)` in register_all_* (3.0).
        ns = re.search(r'get_or_create_js_obj\(\s*cx\s*,\s*\w+\s*,\s*"(\w+)"', text) \
            or re.search(r'JS_GetProperty\(\s*cx\s*,\s*\w+\s*,\s*"(\w+)"\s*,\s*&nsval\s*\)', text)
        prefix = ns.group(1) + "." if ns else ""
        for m in JS_PROTO.finditer(text):
            all_protos.setdefault(m.group(1), prefix + m.group(2))
    chipmunk_jsb(classes, read_all(repo, tag, chipmunk).values())
    for name, text in texts.items():
        if "/manual/" in name:
            manual_jsb(classes, text, all_protos)
        # 3.8+: extendable classes get `X.extend = cc.Class.extend` right
        # after registration (recorded as an `extend` static).
        for m in re.finditer(r'anonEvaluate\(\s*cx\s*,\s*\w+\s*,\s*"\(function \(\) \{ ([\w.]+)\.extend = cc\.Class\.extend; \}\)\(\)"', text):
            entry = add(classes, m.group(1))
            if "extend" not in entry["static"]:
                entry["static"].append("extend")
    for name, text in texts.items():
        # register_all_<module> places the file's classes in one namespace.
        ns = re.search(r'get_or_create_js_obj\(\s*cx\s*,\s*\w+\s*,\s*"(\w+)"', text) \
            or re.search(r'JS_GetProperty\(\s*cx\s*,\s*\w+\s*,\s*"(\w+)"\s*,\s*&nsval\s*\)', text)
        prefix = ns.group(1) + "." if ns else ""
        protos = {m.group(1): m.group(2) for m in JS_PROTO.finditer(text)}
        # Each js_register_<x> function names its class and lists its functions.
        for block in re.split(r"\nvoid js_register_", text)[1:]:
            proto = JS_PROTO.search(block)
            if not proto:
                continue
            entry = add(classes, prefix + proto.group(2))
            # The parent prototype is JS_InitClass's third argument: bare
            # (3.0–3.5), `JS::RootedObject(cx, ...)` (3.6) or
            # `parent_proto(cx, ...)` (3.7+).
            parent = re.search(r"JS_InitClass\(\s*cx\s*,\s*global\s*,\s*(?:JS::RootedObject\(\s*cx\s*,\s*|parent_proto\(\s*cx\s*,\s*)?jsb_(\w+)_prototype\b", block) \
                or re.search(r"parent_proto\(\s*cx\s*,\s*jsb_(\w+)_prototype\s*\)", block)
            if parent and parent.group(1) in protos:
                entry["parents"].append(prefix + protos[parent.group(1)])
            for spec, body in re.findall(r"static JSFunctionSpec (\w+)\[\]\s*=\s*\{(.*?)\};", block, re.S):
                bucket = "static" if spec.startswith("st_") else "methods"
                for m in JS_FN.finditer(body):
                    if m.group(1) not in entry[bucket]:
                        entry[bucket].append(m.group(1))
    return classes, {}, names + chipmunk


# ---- cocos2d-html5 -----------------------------------------------------------

HTML5_CLASS = re.compile(r"^\s*((?:cc|ccs|ccui|sp|cp)\.\w+)\s*=\s*([\w.]+)\.extend\(", re.M)
HTML5_CONST = re.compile(r"^\s*((?:cc|ccs|ccui)\.[A-Z_][A-Z0-9_]+)\s*=\s*([^;\n]+);", re.M)


def html5_api(repo, tag):
    names = files(repo, tag, r"\.js$")
    names = [n for n in names if not re.search(r"(^|/)(test|tests|samples|template|tools|external)/", n)]
    classes, constants = {}, {}
    for name, raw in sorted(read_all(repo, tag, names).items()):
        text = strip_comments(raw)
        for m in HTML5_CLASS.finditer(text):
            cls, parent = m.group(1), m.group(2)
            entry = add(classes, cls, parent if parent != "cc.Class" else None)
            depth, i = 0, text.index("{", m.end())
            start = i
            while i < len(text):
                depth += {"{": 1, "}": -1}.get(text[i], 0)
                i += 1
                if depth == 0:
                    break
            body = text[start + 1:i - 1]
            flat = body
            for _ in range(8):
                flat2 = re.sub(r"\{[^{}]*\}", "", flat)
                if flat2 == flat:
                    break
                flat = flat2
            for mm in re.finditer(r"(?:^|,)\s*(\w+)\s*:\s*function\b", flat):
                if mm.group(1) not in entry["methods"]:
                    entry["methods"].append(mm.group(1))
        for m in HTML5_CONST.finditer(text):
            constants.setdefault(m.group(1), m.group(2).strip())
    return classes, constants, names


def main():
    repo, tag, kind = sys.argv[1:4]
    classes, constants, sources = {"lua-pkg": pkg_api, "quick": quick_api, "lua": lua_api, "lua-doc": lua_doc_api, "jsb": jsb_api, "html5": html5_api}[kind](repo, tag)
    for entry in classes.values():
        entry["methods"].sort()
        entry["static"].sort()
    json.dump({"tag": tag, "kind": kind, "sources": len(sources), "classes": dict(sorted(classes.items())),
               "constants": dict(sorted(constants.items()))}, sys.stdout, ensure_ascii=False, indent=0, sort_keys=True)


if __name__ == "__main__":
    main()
