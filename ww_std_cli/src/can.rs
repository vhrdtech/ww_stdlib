//! The `ww_can` CAN buses: a device serving `ww_can_bus::Can` as a CAN interface of the host bus (`ww_can_bridge`).

inventory::submit! {
    wire_weaver_client::can::CanOpener::new(ww_can_bridge::PREFIX, ww_can_bridge::open, ww_can_bridge::list)
}

#[cfg(test)]
mod tests {
    use wire_weaver_client::can::CanOpener;

    #[test]
    fn ww_can_buses_are_registered() {
        let registered =
            inventory::iter::<CanOpener>().any(|o| o.prefix() == ww_can_bridge::PREFIX);
        assert!(registered, "ww_can_bridge opens ww_can buses");
    }
}
