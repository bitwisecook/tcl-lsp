# BIG-IP C++ binding

[Manual index](../README.md) · [Source](../cpp/manual.dox)

Build bigip.o with a C11 compiler as described in the [C manual](c.md). Include cpp/bigip.hpp and link bigip.o into your POSIX C++17 application. Put f5-query on PATH or supply its path as the second argument.

```cpp
#include "cpp/bigip.hpp"
#include <iostream>

int main() {
    const auto response = bigip::invoke(
        R"({"version":1,"operation":"monitor_policy","input":"/Common/tcp"})");
    std::cout << response << '\n';
}
```

bigip::invoke returns an owned std::string containing the JSON envelope. Use your JSON library to inspect the result or operation error. A transport failure throws std::runtime_error. An embedded NUL throws std::invalid_argument.

Run doxygen c/Doxyfile from the binding directory to generate this manual.

## API reference

- [bigip::invoke](cpp/invoke.md)

[Operations and error codes](protocol/README.md)
