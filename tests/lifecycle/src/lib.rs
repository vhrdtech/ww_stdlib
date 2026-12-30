//! Tests of `ww_lifecycle` and `ww_lifecycle_device` (STD-149).

/// The handlers of the calls that store one part of a choice, for an async server with `held`, `store` and `seen`.
#[cfg(test)]
macro_rules! choice_handlers {
    () => {
        async fn lifecycle_set_time(
            &mut self,
            _cx: &mut Context<'_, impl EventOut>,
            level: RefVec<'_, PathId>,
            time: Option<HoldTime>,
        ) -> RpcResult<Result<(), wire_weaver::Error<'_, ChoiceError>>> {
            let set = self.held.set_time(&mut self.store, &level, time).await;
            self.seen.lock().unwrap().flash = Some(self.store.flash().clone());
            RpcResult::Ready(set)
        }

        async fn lifecycle_stop_without_host(
            &mut self,
            _cx: &mut Context<'_, impl EventOut>,
            level: RefVec<'_, PathId>,
        ) -> RpcResult<Result<(), wire_weaver::Error<'_, ChoiceError>>> {
            let set = self.held.stop_without_host(&mut self.store, &level).await;
            self.seen.lock().unwrap().flash = Some(self.store.flash().clone());
            RpcResult::Ready(set)
        }

        async fn lifecycle_keep_going_without_host(
            &mut self,
            _cx: &mut Context<'_, impl EventOut>,
            level: RefVec<'_, PathId>,
        ) -> RpcResult<Result<(), wire_weaver::Error<'_, ChoiceError>>> {
            let set = self.held.keep_going_without_host(&mut self.store, &level);
            let set = set.await;
            self.seen.lock().unwrap().flash = Some(self.store.flash().clone());
            RpcResult::Ready(set)
        }
    };
}

#[cfg(test)]
mod arming_tests;
#[cfg(test)]
mod blocking_arming_tests;
#[cfg(test)]
mod blocking_tests;
#[cfg(test)]
mod device_tests;
#[cfg(test)]
mod stored_tests;
#[cfg(test)]
mod versions;
