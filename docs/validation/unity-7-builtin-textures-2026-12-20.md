# Unity 7 format-28 built-in textures, 2026-12-20

Dot recovered the stripped `Texture2D` layout from the official Unity
7000.0.0b1 Linux x64 non-development CoreCLR Player support data. The
`Data/Resources/unity default resources` file has the writer stamp
`7000.0.0a21`, target 5, eight type records and 123 objects. Its SHA-256 is
`0820b4efb9a26ef9943497f4b2003570b9b5b43601320cfec9296e3f6465b282`.

The shared asset reader recognizes the stripped Texture2D record through
its writer stamp, target and original type hash. It checks dimensions and
mip ranges before returning the existing texture fields. The shared image
decoder reads the inline Alpha8, ARGB4444 and RGBA32 pixels. Files with
embedded trees continue through the general serialized-file reader.

Both original-package release tests passed. The sample contains 35 nonempty textures and a zero-size Font
Texture placeholder. The fixture compares the decoded dimensions and RGBA
stream against an independent checksum of `a396641356173285`. It also
checks the 1×1 end of an eight-level mip chain and rejection of mismatched
metadata, invalid sizes and an external payload. This covers asset decode.
CoreCLR game startup and the built-in Font object remain unverified.

```sh
UNITY_7_CORECLR_SUPPORT_DATA="$original_support_root" \
UNITY_7_CORECLR_SUPPORT_STATE="$fresh_state_path" \
  cargo test --release --locked -p crysirror-unity --features player,legacy-web --lib \
  unity7_coreclr_builtin28 -- --ignored --nocapture
```
