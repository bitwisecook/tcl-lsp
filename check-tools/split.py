import re,collections
L=[l.split()[1] for l in open(__import__('os').environ.get('F','/home/user/out/check-d45f85a8/w308true-9.0.txt')) if l.startswith('LOST')]
ind_made={'helper','computed','src'};ind_route={'proc','apply','trace','procfix','after','loop','var','cmdvar','evaltext','srcvar','srcproc','expand','path','alias','interp','uplevel','late','src'}
D=[k for k in L if k.split('.')[1] not in ind_made and k.split('.')[3] not in ind_route]
print(len(L),'direct',len(D));C=collections.Counter((k.split('.')[0]+':'+k.split('.')[2]) for k in D);print(C)
print(collections.Counter(k.split('.')[1]for k in D));print(collections.Counter(k.split('.')[3]for k in D))
print([k for k in D if k.split('.')[2] not in('obj','objf','objx','ctor','ctormix')])
