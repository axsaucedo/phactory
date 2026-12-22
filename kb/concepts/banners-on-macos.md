# Banners on macOS


## What macOS asks of an app

- **A bundle with an identifier.** Without one `UNUserNotificationCenter` throws. The name comes from the bundle, the icon is kept from the first time macOS sees it, so it has to be there from the start. `[study]`
- **LaunchServices has to know the bundle.** A new bundle whose program is run directly gets "not allowed for this application" and no question is asked. Started once through `open` it is known, and from then on running the program directly works, from a hidden folder too. `[run]`
- **A signature, but any.** Ad hoc is enough for an app made on the same Mac. `[run]`
- **The owner's yes, once per identifier.** The question is a banner itself, and closing it is a no that stays. The first answer the app gets can be a no while the question is still up, so ask for the settings instead. `[study]`
- **Quiet delivery needs no yes** (`UNAuthorizationOptionProvisional`): banners go to Notification Centre and never on the screen. Good for trying things out, wrong for something that should interrupt. `[run]`

## Showing, replacing, clicking

- The same identifier replaces a banner, and it can be taken away later by another process of the same app. Both take about 30 ms. `[run]`
- `targetContentIdentifier` is lost on the way: the delivered banner does not have it. `userInfo` comes back whole. `[run]`
- Taking away has no answer. Asking for the list afterwards does, and comes after it. `[run]`
- A click starts the app again if it is not running. `[study]`
- How long a banner stays is the owner's setting for the app, not the app's. `[src]`

## How others keep the number down

- **cmux** shows none for the pane in front, and has an option for none while its app is in front at all. It takes a banner away when its pane is looked at. For text from other machines it strips control and direction characters, allows a burst of 5 and then 1 a second, and drops the same text within 5 seconds. `[src]`
- **Claude Code's own** `permission_prompt` comes 6 s after the prompt, for questions too, and `idle_prompt` 60 s after every end, however short the work was. `[study]`

## In phactory

Decided in [adrs/agents.md](../../adrs/agents.md).
