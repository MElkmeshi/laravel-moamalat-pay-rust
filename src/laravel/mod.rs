//! Laravel for Rust integration: the service provider, an HTTP transport, the secure hash and
//! notification routes, and the events the PHP package dispatches.

mod events;
mod routes;
#[cfg(feature = "database")]
mod storage;
mod transport;

use laravel::config::{Config as LaravelConfig, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::{Config, MoamalatPay};

pub use events::{
    ApprovedRefundTransaction, ApprovedSaleTransaction, ApprovedTransaction,
    ApprovedVoidRefundTransaction, ApprovedVoidSaleTransaction, DisallowedRequest,
    ReceivedNotification, UnverifiedTransaction, VerifiedTransaction,
};
pub use routes::{notify, secure_key};
pub use transport::LaravelTransport;

/// The client the service provider registers in the container.
pub type Client = MoamalatPay<LaravelTransport>;

/// Registers the [`Config`] section from the PHP package's environment variables, a shared
/// [`Client`], the secure hash and notification API routes and, with the `database` feature, the
/// notifications migration.
#[derive(Debug, Clone, Copy, Default)]
pub struct MoamalatPayServiceProvider {
    without_routes: bool,
    without_migrations: bool,
    without_storage: bool,
}

impl MoamalatPayServiceProvider {
    /// The provider with routes and migrations.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Leave the routes to the application, which can mount [`secure_key`] and [`notify`] itself.
    #[must_use]
    pub fn without_routes(mut self) -> Self {
        self.without_routes = true;
        self
    }

    /// Leave the notifications table to the application's own migrations.
    #[must_use]
    pub fn without_migrations(mut self) -> Self {
        self.without_migrations = true;
        self
    }

    /// Do not store notifications, only dispatch the events. This also skips the migration.
    #[must_use]
    pub fn without_storage(mut self) -> Self {
        self.without_storage = true;
        self.without_migrations = true;
        self
    }

    /// Whether the webhook stores notifications, which needs the `database` feature.
    #[must_use]
    pub fn stores_notifications(&self) -> bool {
        cfg!(feature = "database") && !self.without_storage
    }
}

impl ServiceProvider for MoamalatPayServiceProvider {
    fn config(&self, config: &mut LaravelConfig, env: &Env) {
        config.set(Config::from_lookup(|name| env.get::<String>(name)));
    }

    fn register(&self, app: &mut Registrar) {
        app.instance(*self);
        app.singleton(|app| async move {
            Ok(MoamalatPay::new(
                app.config().section::<Config>().clone(),
                LaravelTransport,
            ))
        });

        if !self.without_routes {
            let config = app.config().section::<Config>().clone();
            app.routing().api(move |route| {
                route.get(
                    &format!("/{}", config.secure_key_url().trim_matches('/')),
                    secure_key,
                );
                route.post(
                    &format!("/{}", config.notification_url().trim_matches('/')),
                    notify,
                );
            });
        }

        #[cfg(feature = "database")]
        if !self.without_migrations {
            app.migrations().add(storage::migrations());
        }
        #[cfg(not(feature = "database"))]
        let _ = self.without_migrations;
    }
}
