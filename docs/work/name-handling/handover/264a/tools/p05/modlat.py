import re,sys
s=open(sys.argv[1]).read()
s=s.replace('ModuleCommandBindings::analyse(&cu.ir_module, &reg)','scan_module_command_mutations(&cu.ir_module, &reg)')
s=s.replace('ModuleCommandBindings::analyse(&cu.ir_module, registry)','scan_module_command_mutations(&cu.ir_module, registry)')
s=s.replace('.has_opaque_domain()','.has_dynamic_mutation()')
pat=re.compile(r'(!?)(\w+)\s*\.targets\(([^,()]+),\s*"::"\)\s*\.iter\(\)\s*\.any\(\|(\w+)\|\s*\{?\s*\4\.command\s*==\s*"::(\w+)"\s*\}?\s*\)',re.S)
def rep(m):
    neg=m.group(1); var=m.group(2); dest=m.group(3); src=m.group(5)
    # moved => !trusts(src)
    return ('%s.trusts("%s") /* %s */' if neg else '!%s.trusts("%s") /* %s */') % (var, src, dest.strip())
s=pat.sub(rep,s)
s=s.replace('.target_may_be_unknown(','.__may_unknown(')
open(sys.argv[2],'w').write(s)
print(len(pat.findall(open(sys.argv[1]).read())))
