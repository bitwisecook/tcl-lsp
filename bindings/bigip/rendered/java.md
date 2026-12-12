# BIG-IP Java binding

[Manual index](../README.md) · [Source](../java/src/org/tcllsp/bigip/package-info.java)

Offline BIG-IP planning and profiler requests from Java. Compile with the JDK and put f5-query on PATH. Generate the manual with `javadoc -d api src/org/tcllsp/bigip/*.java`.

```java
var client = new org.tcllsp.bigip.Client("f5-query");
var response = client.invoke(
   "{\"version\":1,\"operation\":\"monitor_policy\",\"input\":\"/Common/tcp\"}");
```

## Constructor Details

### Client

```java
public Client(String executable)
```

Create a client using the caller's executable.

Parameters:

`executable` - path to f5-query or a program name on PATH

## Method Details

### invoke

```java
public String invoke(String request) throws IOException, InterruptedException
```

Execute one version 1 request.

Parameters:

`request` - UTF-8 JSON request encoded as a Java string

Returns:

JSON response envelope, including any operation rejection

Throws:

[`IOException`](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/io/IOException.html "class or interface in java.io") - if the process or output fails

[`InterruptedException`](https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/lang/InterruptedException.html "class or interface in java.lang") - if the caller interrupts the wait
