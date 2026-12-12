# Endpoint

[Python manual](../python.md#api-reference)

A typed virtual destination or pool member endpoint. IP addresses use the standard-library `ipaddress` types.

## Example

```python
endpoint = vs.destination
if endpoint is not None:
    print(endpoint.address, endpoint.route_domain, endpoint.port)
```

## address

```python
address: IPv4Address | IPv6Address | str
```

An `IPv4Address`, an `IPv6Address` or a string for a non-IP address.

## folder

```python
folder: str | None
```

Partition or folder prefix when present in the endpoint spelling.

## route_domain

```python
route_domain: int | None
```

Numeric route domain, or `None` when omitted.

## port

```python
port: int | None
```

Numeric port when present. A wildcard can use the numeric value zero. Inspect `port_spelling` for wildcard or other spelling.

## port_spelling

```python
port_spelling: str | None
```

Original port spelling when present.
