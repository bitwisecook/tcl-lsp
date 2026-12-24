when HTTP_REQUEST {
 if {[HTTP::uri] starts_with "/a"} {log local0. [HTTP::uri]; log local0. [HTTP::uri]; log local0. [HTTP::uri]; HTTP::uri [string map {/a /b} [HTTP::uri]]}
 log local0. [HTTP::uri]
 log local0. [HTTP::uri]
}
