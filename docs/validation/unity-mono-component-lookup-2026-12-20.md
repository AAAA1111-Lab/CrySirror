# Unity Mono component lookup and activation

Dot's typed component-reference, hierarchy, inventory, collections, Behaviour,
and GameObject activation packets were carried into CrySirror. The native
entries use the live Unity world and its existing activation and lifecycle
callbacks. Public managed wrappers retain their original IL.

On Linux Mono 2023.1, references return managed objects directly. The
corresponding 2023.2 and Unity 6 wrappers use borrowed CLR handles. The
runtime gives each live object one cached handle as needed. The Unity
unmarshal entry checks the handle against the live world and the CLR heap.
Destroying the object releases the handle. The tests cover unrelated handles
and destroyed receivers as well as object identity.

## Release validation

The fixtures ran original Linux x64 Mono assemblies from 2023.1.22f1,
2023.2.22f1, and one release from each Unity 6 line 6000.0 through
6000.7. The 69 focused cases cover the following behaviors.

- Lookup by class and interface, object and Transform identity, disabled
  components, and absent results.
- Parent and child lookup, depth-first sibling order, and local and
  inherited activation filters.
- Ordered local and recursive arrays and lists, typed list filling, and
  inventory index and count access where the original profile provides it.
- GameObject and Behaviour activation, including managed Awake, OnEnable,
  and OnDisable callbacks.

The regular Unity suite passed 254 tests. The authored C# sources for the
fixtures are under `crates/crysirror-unity/tests/fixtures/modern_mono`.
Build them against the corresponding original Mono player assemblies and
set `UNITY_FRAMEWORK_DIR`, `UNITY_FRAMEWORK_VERSION`,
`UNITY_LOOKUP_FIXTURE`, `UNITY_BEHAVIOUR_FIXTURE`, and
`UNITY_INV_FIXTURE` for the focused tests.
