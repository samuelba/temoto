package dev.samuelba.temoto.core.link

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.cert.X509Certificate
import java.security.spec.ECGenParameterSpec
import javax.security.auth.x500.X500Principal

/** This phone's certificate. Its private key never leaves Android's keystore. */
internal object PhoneIdentity {
    private const val PROVIDER = "AndroidKeyStore"
    private const val ALIAS = "temoto-phone"

    @Synchronized
    fun load(): KeyStore {
        val store = KeyStore.getInstance(PROVIDER).apply { load(null) }
        if (!store.isKeyEntry(ALIAS)) generate()
        return store
    }

    fun fingerprint(): String = (load().getCertificate(ALIAS) as X509Certificate).fingerprint()

    /** The next [load] makes another identity, which no desktop knows. */
    @Synchronized
    fun forget() = KeyStore.getInstance(PROVIDER).apply { load(null) }.deleteEntry(ALIAS)

    private fun generate() {
        val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_SIGN)
            .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
            // TLS hashes the handshake itself and hands the keystore the digest.
            .setDigests(KeyProperties.DIGEST_NONE, KeyProperties.DIGEST_SHA256)
            .setCertificateSubject(X500Principal("CN=Temoto phone"))
            .build()
        KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, PROVIDER).apply { initialize(spec) }
            .generateKeyPair()
    }
}
