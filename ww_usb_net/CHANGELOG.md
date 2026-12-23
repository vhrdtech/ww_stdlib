# ww_usb_net changelog

## Unreleased

### Features

- Unit addresses, DHCP answers, HTTP access rules and stream owners, moved from the Portwright firmware (STD-148).
- `page`: the start page with a product's name, documentation, app and tool filled in.
- `WW_DEV_APP_SITE` at build: a dev build loads the app from another site; a release build refuses it (STD-148).
- Feature `ww_device`: DHCP, page and API servers on `embassy-net`, one API client at a time over WebSocket or UDP.
