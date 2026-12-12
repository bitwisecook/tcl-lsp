# TrafficWeights

[Python manual](../python.md#api-reference)

The blue and green allocation of one site, expressed in basis points. 10,000 basis points equals 100 percent.

## Example

```python
weight = rollout.weights("east")
assert weight.blue + weight.green == 10_000
```

## blue

```python
blue: int
```

Basis points allocated to the current blue release.

## green

```python
green: int
```

Basis points allocated to the candidate green release.
