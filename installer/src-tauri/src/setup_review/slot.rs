//! Ephemeral context identity only; never execution authority.
struct Pending<T> {
    id: String,
    operation: String,
    context: T,
}
pub struct Slot<T> {
    pending: Option<Pending<T>>,
}
impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self { pending: None }
    }
}
impl<T> Slot<T> {
    pub(crate) fn clear(&mut self) {
        self.pending = None;
    }
    pub(crate) fn put(&mut self, operation: &str, context: T) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        self.pending = Some(Pending {
            id: id.clone(),
            operation: operation.into(),
            context,
        });
        id
    }

    pub(crate) fn discard(&mut self, id: &str) {
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.id == id)
        {
            self.pending = None;
        }
    }

    pub(crate) fn take_matching(&mut self, operation: &str, id: &str) -> Result<T, String> {
        if !self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.id == id && pending.operation == operation)
        {
            return Err(
                "This location review is no longer current. Review the current locations again."
                    .into(),
            );
        }
        Ok(self
            .pending
            .take()
            .expect("Matching pending context")
            .context)
    }

    pub(crate) fn take(&mut self, operation: &str, id: Option<&str>) -> Result<T, String> {
        let pending = self
            .pending
            .take()
            .ok_or("Review setup again before starting this change.")?;
        if Some(pending.id.as_str()) != id || pending.operation != operation {
            return Err(
                "The setup review is no longer current. Review setup again before continuing."
                    .into(),
            );
        }
        Ok(pending.context)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn review_ticket_is_one_use_and_requires_exact_operation_and_native_id() {
        let mut state = Slot::<u8>::default();
        let id = state.put("install", 7);
        assert_eq!(state.take("install", Some(&id)).unwrap(), 7);
        assert!(state.take("install", Some(&id)).is_err());
        let id = state.put("repair", 8);
        assert!(state.take("update", Some(&id)).is_err());
        assert!(state.take("repair", Some(&id)).is_err());
    }
    #[test]
    fn failed_new_preparation_clears_the_previous_context() {
        let mut state = Slot::<u8>::default();
        let old = state.put("install", 1);
        state.clear();
        assert!(state.take("install", Some(&old)).is_err());
    }
    #[test]
    fn cancel_drops_only_the_matching_context_not_a_newer_review() {
        let mut state = Slot::<u8>::default();
        let old = state.put("install", 1);
        let new = state.put("install", 2);
        state.discard(&old);
        assert_eq!(state.take("install", Some(&new)).unwrap(), 2);
        let id = state.put("repair", 3);
        state.discard(&id);
        assert!(state.take("repair", Some(&id)).is_err());
    }
    #[test]
    fn superseded_missing_or_guessed_review_ids_never_resolve_a_context() {
        let mut state = Slot::<u8>::default();
        let first = state.put("install", 1);
        let second = state.put("install", 2);
        assert_ne!(first, second);
        assert!(state.take("install", Some(&first)).is_err());
        assert!(state.take("install", Some(&second)).is_err());
        state.put("repair", 3);
        assert!(state.take("repair", None).is_err());
        state.put("repair", 4);
        assert!(state
            .take("repair", Some("caller supplied location"))
            .is_err());
    }
    #[test]
    fn stale_location_save_cannot_consume_a_newer_pending_review() {
        let mut state = Slot::<u8>::default();
        let old = state.put("locations", 1);
        let new = state.put("locations", 2);
        assert!(state.take_matching("locations", &old).is_err());
        assert_eq!(state.take_matching("locations", &new).unwrap(), 2);
        assert!(state.take_matching("locations", &new).is_err());
    }
}
