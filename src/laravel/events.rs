use std::ops::Deref;

use crate::Notification;

/// A notification as the webhook received it.
#[derive(Debug, Clone, PartialEq)]
pub struct ReceivedNotification {
    id: Option<i64>,
    notification: Notification,
    verified: bool,
    ip: String,
}

impl ReceivedNotification {
    pub(crate) fn new(
        id: Option<i64>,
        notification: Notification,
        verified: bool,
        ip: String,
    ) -> Self {
        Self {
            id,
            notification,
            verified,
            ip,
        }
    }

    /// The row ID in the notifications table, with the `database` feature.
    #[must_use]
    pub fn id(&self) -> Option<i64> {
        self.id
    }

    /// The notification's fields.
    #[must_use]
    pub fn notification(&self) -> &Notification {
        &self.notification
    }

    /// Whether its `SecureHash` verified.
    #[must_use]
    pub fn verified(&self) -> bool {
        self.verified
    }

    /// The address it came from.
    #[must_use]
    pub fn ip(&self) -> &str {
        &self.ip
    }
}

macro_rules! notification_event {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq)]
        pub struct $name(ReceivedNotification);

        impl $name {
            pub(crate) fn new(notification: ReceivedNotification) -> Self {
                Self(notification)
            }

            /// The notification that triggered the event. The event also dereferences to it.
            #[must_use]
            pub fn received(&self) -> &ReceivedNotification {
                &self.0
            }
        }

        impl Deref for $name {
            type Target = ReceivedNotification;

            fn deref(&self) -> &ReceivedNotification {
                &self.0
            }
        }
    };
}

notification_event!(
    /// A notification whose `SecureHash` verified.
    VerifiedTransaction
);
notification_event!(
    /// A notification whose `SecureHash` did not verify. Do not trust its fields.
    UnverifiedTransaction
);
notification_event!(
    /// A verified notification with `ActionCode` `00`.
    ApprovedTransaction
);
notification_event!(
    /// A verified, approved sale.
    ApprovedSaleTransaction
);
notification_event!(
    /// A verified, approved refund.
    ApprovedRefundTransaction
);
notification_event!(
    /// A verified, approved void of a sale.
    ApprovedVoidSaleTransaction
);
notification_event!(
    /// A verified, approved void of a refund.
    ApprovedVoidRefundTransaction
);

/// A notification from an address outside the allowed IPs, which the webhook rejected with `403`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisallowedRequest {
    ip: String,
}

impl DisallowedRequest {
    pub(crate) fn new(ip: String) -> Self {
        Self { ip }
    }

    /// The rejected address.
    #[must_use]
    pub fn ip(&self) -> &str {
        &self.ip
    }
}
