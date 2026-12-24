# Kubernetes

One YAML document for each `{data}` section. The root needs `apiVersion` and `kind`. The file is not checked against the Kubernetes schema; use `kubectl` for that.

Cannot express:

- `money`, `quantity`, `span` and `period`. The export stops.
- A secret reference other than `k8s:name/key` as the `value` of an environment variable.
- A `Secret` object with `data` or `stringData`. Make it with a tool for secrets.
- Comments, anchors and templates such as Helm.
