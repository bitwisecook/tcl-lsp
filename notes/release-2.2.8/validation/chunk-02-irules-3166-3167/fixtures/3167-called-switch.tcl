proc p {} { return 1 }
when HTTP_REQUEST {
    switch [call p] {1 {log local0. a} default {log local0. b}}
}
