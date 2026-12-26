# The states of a pane

```mermaid
stateDiagram-v2
    [*] --> Working
    Working --> Waiting: asks
    Waiting --> Working: he answers
    Working --> Done
    Done --> [*]
    note right of Waiting
        It is raised alone,
        with its age
    end note
```
