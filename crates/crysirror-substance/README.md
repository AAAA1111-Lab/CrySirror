# crysirror-substance

Shared CPU material graph evaluator. Adapted from [open-sbsar 0.2.0](https://github.com/wtfmydarling/open-sbsar/tree/0014ffab281bc8b03d5853970613f275ba43a1ba/lab/sdrt)
under the MIT option (see LICENSE-MIT). The published source archive SHA-256 is
`2f15c3c137173effa57d32a58a5ce50788b80cbe944ae32721656b1f51cb3bfc`.

Callers supply bytes and own the lifetimes of packages, per-material instances
and output images. File loading, CLI, research probes and Vulkan backend are excluded.
