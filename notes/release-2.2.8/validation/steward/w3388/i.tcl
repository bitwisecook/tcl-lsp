when HTTP_REQUEST {
 log local0. [HTTP::uri]
 log local0. [HTTP::uri]
 log local0. [HTTP::uri]
 log local0. [HTTP::uri]
 log local0. [HTTP::uri]
}
when HTTP_RESPONSE {
 log local0. "a long repeated text here"
 log local0. "a long repeated text here"
 log local0. "a long repeated text here"
}
