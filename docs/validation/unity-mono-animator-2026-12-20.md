# Recent Mono Animator state, layers, and evaluation

The bindings adapt Dot's parameter, state and layer, Play and CrossFade, and
evaluation patches for mounted Linux Mono 2023.2.22f1, 6000.0.85f2 and
6000.7.0f1. The original managed modules and installed target determine the
available call shapes. Each Animator uses its own controller state while
sharing the existing clip sampling and pose application code.

Twenty-four Release tests passed. They execute original public managed
wrappers for typed parameters, trigger-driven transitions, current and next
state, layer names and weights, and explicit Play and CrossFade commands.
The tests observe retained Transform poses, live transition clocks, overlay
weight changes, and isolation of two controllers. Explicit Animator.Update
consumes pending commands and updates the selected pose without advancing the
host clock. The cases also cover stale receivers, invalid selectors, native
string-output disposal and unsupported recorder state.

Supply the corresponding original Mono modules and authored controller
scene using `UNITY_MONO_ANIMATOR_PARAM_FIXTURE`,
`UNITY_MONO_ANIMATOR_LAYER_FIXTURE`, `UNITY_MONO_ANIMATOR_PLAY_FIXTURE`, or
`UNITY_MONO_ANIMATOR_EVAL_FIXTURE` for the matching ignored test family.
