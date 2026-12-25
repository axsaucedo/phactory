import shadercheck as S
try:
    c=S.Client(d); sh=S.Shader()
    for i,n in enumerate(names): d.agent("newtab",f"a{i}",n)
    d.do("kill",pane="p1"); c.run(.5)
    d.do("focus",pane="a0"); shot("rest")
finally: d.close()
