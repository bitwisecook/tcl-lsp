#include <stdio.h>
#include <tcl.h>
int main(int argc, char **argv) {
    const char *values[] = {"-4294967295", "-3000000000", "-2147483649", "-2147483648", "2147483648", "4294967295", "4294967296"};
    (void)argc;
    Tcl_FindExecutable(argv[0]);
    Tcl_Interp *interp = Tcl_CreateInterp();
    for (size_t i = 0; i < sizeof(values)/sizeof(values[0]); i++) {
        Tcl_Obj *obj = Tcl_NewStringObj(values[i], -1);
        int value = 0;
        Tcl_IncrRefCount(obj);
        int code = Tcl_GetIntFromObj(interp, obj, &value);
        if (code == TCL_OK) printf("int %s %d %d\n", values[i], code, value);
        else {
            Tcl_Obj *opts = Tcl_GetReturnOptions(interp, code);
            Tcl_Obj *key = Tcl_NewStringObj("-errorcode", -1);
            Tcl_Obj *error = NULL;
            Tcl_IncrRefCount(opts);
            Tcl_IncrRefCount(key);
            Tcl_DictObjGet(interp, opts, key, &error);
            printf("int %s %d %s | %s\n", values[i], code, Tcl_GetStringResult(interp), error ? Tcl_GetString(error) : "<none>");
            Tcl_DecrRefCount(key);
            Tcl_DecrRefCount(opts);
        }
        Tcl_DecrRefCount(obj);
        Tcl_ResetResult(interp);
    }
    printf("count c180 %td\n", Tcl_NumUtfChars("\xc1\x80", 2));
    printf("count 80a %td\n", Tcl_NumUtfChars("\x80" "a", 2));
    printf("count truncated %td\n", Tcl_NumUtfChars("a\xe2\x82", 3));
    printf("count modifiednul %td\n", Tcl_NumUtfChars("a\xc0\x80" "b", 4));
    printf("count valid %td\n", Tcl_NumUtfChars("h\xc3\xa9llo", 6));
    printf("compare 80-81 %d\n", Tcl_UtfNcmp("\x80", "\x81", 1));
    printf("compare c180-c161 %d\n", Tcl_UtfNcmp("\xc1\x80", "\xc1" "a", 2));
    printf("compare nul-empty %d\n", Tcl_UtfNcmp("\xc0\x80", "", 1));
    Tcl_DeleteInterp(interp);
    Tcl_Finalize();
    return 0;
}
