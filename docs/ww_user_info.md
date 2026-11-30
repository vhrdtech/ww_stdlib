---
level: basic
---

# ww_user_info

A name and notes the user gives a unit, shown by `ww list`.

```rust
#[ww_trait]
pub trait UserInfo {
    const CAPABILITIES: UserInfoCaps;
    #[effect(persist)]
    property!(rw name: MaxLen<&'i str, 32>, UserInfoError);
    #[optional]
    #[effect(persist)]
    property!(rw notes: MaxLen<&'i str, 256>, UserInfoError);
}
```

`CAPABILITIES` (`name_max: Bytes<u8, Range<0, 32>>`, `notes_max: Bytes<u16, Range<0, 256>>`, `persistent`) says
what this device keeps. A device may keep less than the limits of 32 and 256 bytes (`MAX_NAME_LEN`,
`MAX_NOTES_LEN`). A device without room for notes leaves them out with `omit = ["user.notes"]`. Its `notes_max` is
then 0. `CAPABILITIES` is a [`const` item](../api/properties.md#const-items), usually a Rust const in the consts impl
of the [[server]].

## Errors

A write returns `UserInfoError::TooLong { max }` with what the device keeps, or a [common error](ww_error.md).
`CommonError::Busy` means that the storage can't be touched right now, and `CommonError::Fault` that saving failed.
The [[property]] syntax has no `#[errors]` list per property yet, so the doc comment names the variants that a device
returns.

## Persistence

* When `persistent`, **a write is saved before the call answers**: `Ok` means it survives a power cut.
* A device writes its storage **only when the value changed**, so a host may write the same value again freely
  (flash wear).
* A failed write leaves the old value in place.
