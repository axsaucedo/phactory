# Who asks whom

- In a list it stands under its item:

  ```mermaid
  sequenceDiagram
      participant O as Owner
      participant G as Global session
      actor W as Worker
      O->>+G: Do this
      Note over G: One question at a time
      alt it is clear
          G->>W: Here is the task
          W-->>G: Done, and how it was checked
      else it is not
          G-)O: A question
      end
      G-->>-O: It is done
  ```

- The next item.
