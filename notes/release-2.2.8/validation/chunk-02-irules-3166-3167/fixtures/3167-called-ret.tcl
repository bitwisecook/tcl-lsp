proc p {} { return 1 }
when HTTP_REQUEST {
    return [call p]
}
