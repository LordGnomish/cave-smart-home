import json,subprocess,sys
binary=sys.argv[1]
cases=[(True,1,True),(True,2,True),(True,2,False),(True,0,False),(True,1,False),(False,0,False),(False,0,False),(False,0,False)]
for i,(valid,power,bright) in enumerate(cases):
    p=subprocess.run([binary,str(i)],capture_output=True,text=True,timeout=5)
    want=dict(fixture=i,raw_valid=valid,synthetic_power=power,synthetic_brightness=bright,untrusted_power=0,untrusted_brightness=False,trusted=False)
    if p.returncode or json.loads(p.stdout)!=want: raise SystemExit(f"case {i} failed: {p.returncode} {p.stdout} {p.stderr}")
    print(f"PASS fixture {i}")
for args in ([],["8"],["-1"],["0","1"],["bad"]):
    p=subprocess.run([binary,*args],capture_output=True,text=True,timeout=5)
    if p.returncode!=2 or p.stdout: raise SystemExit(f"invalid args not denied: {args}")
print("8 raw-to-native fixture cases + 5 argument denials passed")
