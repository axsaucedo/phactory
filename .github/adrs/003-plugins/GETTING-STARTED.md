


## 1. What it is






```mermaid
flowchart LR
```


```mermaid
sequenceDiagram
    participant ph
    participant you as You
    you->>ph: C-a N
```






```sh
sh .github/adrs/003-plugins/try-it.sh
```

```
```



```sh
make -C agentic-multiplexer dev-reinstall
```


```
```


```sh
ph --dev
```


```sh
```




































```sh
```





```sh
```






```sh
about = the open tasks of this folder
run = ./tasks
view = ./tasks --view
key = t
size = 60x50
#!/bin/sh
grep -rn --exclude-dir=.git TODO . | head -20
[ "$1" = --view ] && read -r _
exit 0
```

```
```













```sh
```



