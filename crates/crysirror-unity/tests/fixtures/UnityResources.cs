// SPDX-License-Identifier: MPL-2.0
using UnityEngine;

public static class UnityResources {
    public static string[] Hashes() {
        // This isolated session can start with several manifests loaded
        // (base and expansions). Loading a duplicate CAB returns null.
        foreach (var loaded in AssetBundle.GetAllLoadedAssetBundles()) {
            if (loaded.Contains("AssetBundleManifest")) loaded.Unload(true);
        }
        var bundle = AssetBundle.LoadFromFile("abdata/abdata");
        if (object.ReferenceEquals(bundle, null)) throw new System.Exception("bundle not loaded");
        var manifest = (AssetBundleManifest)bundle.LoadAsset("AssetBundleManifest");
        if (object.ReferenceEquals(manifest, null)) throw new System.Exception("manifest not loaded");
        var names = manifest.GetAllAssetBundles();
        var result = new string[names.Length];
        for (int i = 0; i < names.Length; ++i) {
            result[i] = manifest.GetAssetBundleHash(names[i]).ToString();
        }
        bundle.Unload(true);
        return result;
    }
    public static AnimationClip Clip() {
        return new AnimationClip();
    }
#if TEXT_ASSET_STRING
    public static int TextBytes() {
        var asset = new TextAsset("漢字");
        var a = asset.bytes;
        if (a.Length != 6 || a[0] != 0xe6 || a[5] != 0x97) return 1;
        a[0] = 0;
        if (asset.bytes[0] != 0xe6 || asset.text != "漢字") return 2;
        return 0;
    }
#endif
}
