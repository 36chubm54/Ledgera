package app.ledgera.bridge

import app.ledgera.runtime.AndroidSecretStore

internal val providerCredentials: ProviderCredentialStore = object : ProviderCredentialStore {
    override fun status(providerId: String): String = runCatching { AndroidSecretStore.read(name(providerId)) }.fold(
        onSuccess = { if (it == null) "Missing" else "Configured" },
        onFailure = { "Secure storage unavailable" },
    )

    override fun resolve(providerId: String): String = AndroidSecretStore.read(name(providerId)).orEmpty()

    override fun save(providerId: String, secret: String) = AndroidSecretStore.save(name(providerId), secret)

    private fun name(providerId: String) = "provider.${providerId.trim().lowercase()}"
}
