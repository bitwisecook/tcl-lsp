# application_plan

[Protocol reference](README.md)

## Input

An application release manifest with `topology`, `blue_revision`,
`green_revision`, `ingress`, and `rollout`. The manifest defines the
authorities, topology, and blue and green targets available at each site.
The rollout strategy is `blue_green` or `canary`.

## Output

The application name, blue and green revision names, and ordered `stages`.
Each stage carries `stage`, `promotion`, `estate_revision`,
`allocations`, and `steps`. Allocations are indexed by site and each contains
an `ingress` ID and `before` and `after` arrays of `target` and
`basis_points`. Each step carries an `id`, `requires`, and `activation`.
The plan previews changes; applying or rolling back a fixture uses the
[Python fixture rollout](../python/fixture-rollout.md).

## Example

From the repository root, wrap the [two-site checkout release](../../../../docs/design/f5/examples/checkout-two-site-release.json).

```sh
jq '{version:1, operation:"application_plan", input:.}'   docs/design/f5/examples/checkout-two-site-release.json |
  f5-query binding | jq '.result.stages[] | {stage, promotion, allocations}'
```
