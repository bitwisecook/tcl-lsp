import re,sys
def parse(path):
    src=open(path).read()
    i=src.index('tclInstructionTable[] = {')
    j=src.index('\n};',i)
    body=src[i:j]
    body=re.sub(r'/\*.*?\*/','',body,flags=re.S)
    out=[]
    # 9.0 style: {"name", size, stack, nops, {ops}}
    for m in re.finditer(r'(DEPRECATED_INSTRUCTION_ENTRY\d?|TCL_INSTRUCTION_ENTRY\d?)\(\s*"([^"]+)"\s*,([^)]*)\)',body):
        kind,name,rest=m.groups()
        parts=[p.strip() for p in rest.split(',')]
        if kind.endswith('ENTRY'): size='1'; ops=[]
        else: size=parts[0]; ops=parts[2:]
        out.append((m.start(),name,'D' if kind.startswith('DEP') else '',size,' '.join(ops)))
    for m in re.finditer(r'\{\s*"([^"]+)"\s*,\s*([^,]+),\s*([^,]+),\s*(\d+)\s*,\s*\{([^}]*)\}\s*\}',body):
        name,size,stack,n,ops=m.groups()
        ops=[o.strip() for o in ops.split(',') if o.strip()!='OPERAND_NONE']
        out.append((m.start(),name,'',size.strip(),' '.join(ops)))
    out.sort()
    return [(k,)+o[1:] for k,o in enumerate(out)]
a=parse(sys.argv[1]); b=parse(sys.argv[2])
print(len(a),len(b))
for k in range(max(len(a),len(b))):
    x=a[k] if k<len(a) else None; y=b[k] if k<len(b) else None
    flag='' if x and y and x[1:]==y[1:] else '*'
    print(f"{k:3} {flag:1} {str(x[1:]) if x else '-':60} | {str(y[1:]) if y else '-'}")
