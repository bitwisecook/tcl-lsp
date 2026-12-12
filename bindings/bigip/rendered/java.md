# BIG-IP Java binding

[Manual index](../README.md) · [Source](../java/src/org/tcllsp/bigip/package-info.java)

Offline BIG-IP planning and profiler requests from Java. Compile with the JDK and put f5-query on PATH. Generate the manual with `javadoc -d api src/org/tcllsp/bigip/*.java`.

```java
var client = new org.tcllsp.bigip.Client("f5-query");
var response = client.invoke(
   "{\"version\":1,\"operation\":\"monitor_policy\",\"input\":\"/Common/tcp\"}");
```

## API reference

- [Client](java/client.md)
- [Client constructor](java/client.md#client)
- [Client.invoke](java/client.md#invoke)

[Operations and error codes](protocol/README.md)
