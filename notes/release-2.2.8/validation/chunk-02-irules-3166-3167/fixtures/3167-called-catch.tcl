proc p {} { return 1 }
when HTTP_REQUEST {
    catch {call p}
}
