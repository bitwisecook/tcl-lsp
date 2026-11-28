#!/usr/bin/env python3
"""tidy.py FILES... : move install_surfaces() below leading in-fn `use` items; `!(a == b)` -> `a != b`."""
import re,sys
for p in sys.argv[1:]:
    s=open(p).read()
    pat=re.compile(r'([ \t]*)crate::install_surfaces\(\);\n((?:[ \t]*//[^\n]*\n)*)((?:[ \t]*use [^;]+;\n)+)')
    s=pat.sub(lambda m: m.group(2)+m.group(3)+m.group(1)+'crate::install_surfaces();\n', s)
    s=re.sub(r'!\(\(([^()]+?)\.native_object_identity\(\) == ([^()]+?)\.native_object_identity\(\)\)\)', r'(\1.native_object_identity() != \2.native_object_identity())', s)
    s=re.sub(r'!\(([^()]+?)\.native_object_identity\(\) == ([^()]+?)\.native_object_identity\(\)\)', r'\1.native_object_identity() != \2.native_object_identity()', s)
    open(p,'w').write(s)
