package app.ledgera.bridge

/** Where the keys of the rate providers live. Each platform names its own as `providerCredentials`. */
interface ProviderCredentialStore {
    fun status(providerId: String): String

    /** Blank when there is none. */
    fun resolve(providerId: String): String

    fun save(providerId: String, secret: String)
}
