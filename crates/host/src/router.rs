//! The main listener's router: the composed routes with the admin token on each module's admin routes, the static
//! files as the fallback, then the Host and Origin guard and the template headers.

use axum::{Router, http::Uri, middleware};

use crate::{admin, compose::Composed, guard, static_file, templates};

pub(crate) fn router(composed: Composed) -> Router {
    let Composed {
        guard: guard_state,
        csp,
        admin,
        protected,
        public,
        chat: _,
        played: _,
        hotkeys: _,
    } = composed;
    let mut router = Router::new();
    for routes in public {
        router = router.merge(routes);
    }
    for routes in protected {
        router = router.merge(routes.layer(middleware::from_fn_with_state(
            admin.clone(),
            admin::require_token,
        )));
    }
    router
        .merge(admin::routes(admin))
        .fallback(move |uri: Uri| std::future::ready(static_file(&uri, &csp)))
        .layer(middleware::from_fn_with_state(guard_state, guard))
        .layer(middleware::from_fn(templates::headers))
}
