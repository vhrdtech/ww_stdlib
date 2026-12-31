# ww_usb_net changelog

## Unreleased

### Breaking

- The feature `arming` with `ApiServer::with_arming(&ARMS)` replaces `lifecycle` with `with_lifecycle(&HOLDS)` (STD-148).

### Features

- Unit addresses, DHCP answers, HTTP access rules and stream owners, moved from the Portwright firmware (STD-148).
- `page`: the start page with a product's name, documentation, app and tool filled in.
- `WW_DEV_APP_SITE` at build: a dev build loads the app from another site; a release build refuses it (STD-148).
- Feature `ww_device`: DHCP, page and API servers on `embassy-net`, one API client at a time over WebSocket or UDP.
- Feature `arming`: a network client can arm levels, with `with_arming`, `on_device_start`, `on_going_down` and `with_send_limit` (STD-148).
