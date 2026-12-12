# Client

[Java manual](../java.md#api-reference)

Runs one UTF-8 JSON request over the installed f5-query executable.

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


See the [package example](../java.md#api-reference) for creating the client and handling its response.
