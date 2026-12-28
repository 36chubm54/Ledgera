package app.ledgera.bridge

/** Nothing is kept until the Android Keystore is connected: a key must never land in a plain file. */
internal val providerCredentials: ProviderCredentialStore = object : ProviderCredentialStore {
    override fun status(providerId: String): String = "Secure storage unavailable"
    override fun resolve(providerId: String): String = ""
    override fun save(providerId: String, secret: String): Unit = error("Secure storage unavailable")
}
