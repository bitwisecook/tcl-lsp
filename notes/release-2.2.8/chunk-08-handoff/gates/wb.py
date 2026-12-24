import sys,re,datetime
p='WHITEBOARD.md';s=open(p).read();a=s.index('### 08 Editor');b=s.index('<!-- end 08');sec=s[a:b]
n=datetime.datetime.now(datetime.UTC).strftime('%Y-%m-%dT%H:%MZ')
sec=re.sub(r'- Last check-in:.*',f'- Last check-in: {n}',sec)
for a_ in sys.argv[1:]:
    k,v=a_.split('=',1); v=v.replace('@NOW',n)
    if k.startswith('+'): sec=re.sub(rf'(- {re.escape(k[1:])}:.*\n)',lambda m:m.group(1)+'  - '+v+'\n',sec,count=1)
    else: sec=re.sub(rf'- {re.escape(k)}:.*',lambda m:f'- {k}: {v}',sec,count=1)
open(p,'w').write(s[:a]+sec+s[b:])
