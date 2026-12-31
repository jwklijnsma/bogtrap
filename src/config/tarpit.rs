use laravel::config::Section;

#[derive(Clone, Section)]
pub struct Tarpit {
    /// The private port of the gate.
    #[env("TP_GATE_URL", default = "http://127.0.0.1:7001")]
    pub gate_url: String,

    /// Secret shared with the gate: the same value on both sides.
    #[env("TP_GATE_TOKEN", required)]
    pub gate_token: String,

    /// Show the page that explains Tarpit to people who are not signed in. Off: only the sign-in.
    #[env("TP_PUBLIC_PAGE", default = true)]
    pub public_page: bool,

    /// Everybody must set up two-factor authentication.
    #[env("TP_REQUIRE_2FA", default = false)]
    pub require_2fa: bool,

    /// Single sign-on with an OpenID Connect provider: on when issuer, client id and secret are set.
    #[env("TP_OIDC_ISSUER", default = "")]
    pub sso_issuer: String,
    #[env("TP_OIDC_CLIENT_ID", default = "")]
    pub sso_client_id: String,
    #[env("TP_OIDC_CLIENT_SECRET", default = "")]
    pub sso_client_secret: String,

    /// The name on the button.
    #[env("TP_OIDC_NAME", default = "single sign-on")]
    pub sso_name: String,

    /// Groups that may sign in, comma separated. Empty: everybody the provider lets through.
    #[env("TP_OIDC_ALLOWED_GROUPS", default = "")]
    pub sso_allowed_groups: String,

    /// Groups that become operator or administrator. Both empty: roles are managed in the panel.
    #[env("TP_OIDC_OPERATOR_GROUPS", default = "")]
    pub sso_operator_groups: String,
    #[env("TP_OIDC_ADMIN_GROUPS", default = "")]
    pub sso_admin_groups: String,

    /// Link to an existing account by an address the provider does not call verified. Only when
    /// users cannot choose their own address at the provider.
    #[env("TP_OIDC_LINK_BY_EMAIL", default = false)]
    pub sso_link_by_email: bool,
}

impl Tarpit {
    /// Issuer, client id and secret, when all three are set.
    pub fn sso_client(&self) -> Option<(String, String, String)> {
        let set = |value: &String| Some(value.trim().to_string()).filter(|v| !v.is_empty());
        Some((set(&self.sso_issuer)?, set(&self.sso_client_id)?, set(&self.sso_client_secret)?))
    }
}

pub fn settings() -> Tarpit {
    laravel::config().section::<Tarpit>().clone()
}
