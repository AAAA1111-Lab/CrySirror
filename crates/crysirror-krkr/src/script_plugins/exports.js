// SPDX-License-Identifier: MPL-2.0
// Install once per realm. Keep the dispatcher private and bind each proxy to
// one owner-issued ticket. No script property contains a host object handle.
(() => {
    const { get, has, ownKeys, getOwnPropertyDescriptor } = Reflect;
    const ProxyType = Proxy, Keys = Set;
    const root = globalThis;
    root.createTJSClass = function (name, ...parents) {
        const type = String(name).split(".").reduce((o, k) => o[k], root.krkr);
        if (typeof type !== "function") throw new TypeError("expected TJS class");
        // TJS resolves inherited methods against the actual instance.
        return type;
    };
    return function wrap(dispatch, kind) {
        const target = kind === 1 ? function () {} : kind === 2 ? [] : {};
        function fixed(k) {
            const desc = getOwnPropertyDescriptor(target, k);
            return desc && !desc.configurable;
        }
        let proxy;
        proxy = new ProxyType(target, {
            apply(_, receiver, args) { return dispatch("call", receiver, ...args); },
            construct(_, args, constructor) {
                const instance = dispatch("new", null, ...args);
                if (constructor !== proxy) Object.setPrototypeOf(instance, constructor.prototype);
                return instance;
            },
            get(o, k, receiver) {
                if (typeof k === "symbol") return get(o, k, receiver);
                if (k === "tjsIsValid") return () => dispatch("valid");
                if (k === "tjsOverride") return (key, value) =>
                    dispatch("override", String(key), value ?? receiver[key], receiver);
                if (kind === 2 && k === "length") return dispatch("get", "count");
                if (fixed(k)) return get(o, k, receiver);
                const v = dispatch("get", k);
                return v === undefined ? get(o, k, receiver) : v;
            },
            set(o, k, v) {
                if (typeof k === "symbol") return Reflect.set(o, k, v);
                return dispatch("set", kind === 2 && k === "length" ? "count" : k, v);
            },
            deleteProperty(o, k) {
                return typeof k === "symbol" ? Reflect.deleteProperty(o, k) :
                    !fixed(k) && dispatch("delete", k);
            },
            has(o, k) { return has(o, k) || typeof k === "string" && dispatch("has", k); },
            ownKeys(o) { return [...new Keys([...ownKeys(o), ...dispatch("keys")])]; },
            getOwnPropertyDescriptor(o, k) {
                if (typeof k === "string" && !fixed(k) && dispatch("has", k))
                    return { configurable: true, enumerable: true, writable: true, value: dispatch("get", k) };
                return getOwnPropertyDescriptor(o, k);
            }
        });
        return proxy;
    };
})()
