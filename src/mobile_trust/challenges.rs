//! Cérémonies de connexion simultanées, bornées et propres aux clés déjà approuvées.
use super::*;

impl Trust {
    pub(super) fn cancel_auth(&mut self, id: Uuid) {
        self.challenges.retain(|_, c| {
            c.phones.retain(|phone| *phone != id);
            !c.phones.is_empty()
        });
    }
    pub(super) fn auth_options(
        &mut self,
        host: Host,
        id: Uuid,
    ) -> Outcome<(Uuid, RequestChallengeResponse)> {
        self.begin_login(host, id, vec![id])
    }
    pub(super) fn begin_login(
        &mut self,
        host: Host,
        selector: Uuid,
        phones: Vec<Uuid>,
    ) -> Outcome<(Uuid, RequestChallengeResponse)> {
        self.ready(host)?;
        if !selector.is_nil()
            && host.desktop.is_none()
            && !self.grant(host, selector)?.scope.devices
        {
            return Err(Denied::Inactive);
        }
        self.challenges.retain(|_, c| host.now < c.until);
        // Une demande nommée par téléphone, et un petit lot distinct pour les redécouvertes.
        let limit = if selector.is_nil() { DEVICES } else { 1 };
        if self
            .challenges
            .values()
            .filter(|c| c.selector == selector)
            .count()
            >= limit
        {
            return Err(Denied::Inactive);
        }
        if phones.is_empty() {
            return Err(Denied::Unauthorized);
        }
        let keys = phones
            .iter()
            .map(|id| self.grant(host, *id).map(|g| g.credential.clone()))
            .collect::<Outcome<Vec<_>>>()?;
        let (options, state) = self
            .auth
            .start_passkey_authentication(&keys)
            .map_err(|_| Denied::Unauthorized)?;
        let ceremony = Uuid::new_v4();
        self.challenges.insert(
            ceremony,
            Challenge {
                selector,
                desktop: host.desktop,
                phones,
                state,
                until: host.now + CHALLENGE,
            },
        );
        Ok((ceremony, options))
    }
}
