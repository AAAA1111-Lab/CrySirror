# Unity 5.6.7f1 Win64 Mono JNI availability, 2026-12-20

Dot's original Win64 Player comparison records 146 Android JNI and
JNI helper declarations that raise `System.MissingMethodException` in
this release. The original 5.6.7f1 UnityEngine module
`70f94622-f0ee-40e4-ba11-dc128c0be4a6` has the same verified token set
as 5.6.2f1.

The adapter reproduces that managed exception for those exact profiles.
The release tests invoke each of the 146 declared methods in both
versions, check the exception and the unchanged output arguments, and
verify that the classification does not apply to a Win32 target.
