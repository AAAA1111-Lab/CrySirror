# Recent Mono Resources and scene preload order

Dot's mounted Linux Mono bindings load serialized TextAssets through the
original Resources wrappers. The owner checks require the matching format-22
player ResourceManager and the verified original CoreModule. Synchronous
and asynchronous routes use the same serialized catalogue, wrapper cache,
bytes, and retirement operations. Assets remain live for the applicable
scene and quit callbacks until explicit release or teardown.

Eighteen Release cases passed on 2023.2.22f1, 6000.0.85f2 and 6000.7.0f1.
They exercise synchronous load, reuse, unload and reload, original
ResourceRequest publication and completion callbacks, and shutdown of live
resources. The scene preload tests compare both forced and unforced scene
entry. The forced call publishes earlier deferred TextAsset requests before
the new scene starts. Later and reentrant requests keep their ordinary
schedule. The regular Release suite also passed 265 tests.
