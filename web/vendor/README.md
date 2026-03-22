Vendored web assets:

- `marked.umd.js`
  Source: local npm cache for `marked`
- `mathjax/tex-svg.js`
  Source: `https://cdn.jsdelivr.net/npm/mathjax@3/es5/tex-svg.js`

Keep these files local-first. Runtime CDN dependencies should not be reintroduced
without a specific reason.
