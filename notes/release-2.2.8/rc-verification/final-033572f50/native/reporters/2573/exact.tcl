foreach class {
    class1
    class2
    class3
} {
   # 1 reference | 1 reference | 1 reference
    oo::define $class {
        # 0 references | 0 references | 0 references
        method myMethod {args} {

        }
    }
}
