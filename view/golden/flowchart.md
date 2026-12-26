# How a change gets in

A diagram stands between the words, as wide as it needs to be.

```mermaid
flowchart TD
    idea([An idea]) --> plan["Write the plan<br/><i>one page</i>"]
    plan --> ok{Is it clear?}
    ok -- no --> plan
    ok -->|yes| build
    subgraph work["The work"]
        build[Build it] ==> check[Check it]
        check -.-> store[(What we learned)]
    end
    check --> done(Merged):::good
    classDef good fill:#d4edda,stroke:#28a745,color:#155724,rx:8
    click plan "https://example.com"
```

And the text goes on under it.
