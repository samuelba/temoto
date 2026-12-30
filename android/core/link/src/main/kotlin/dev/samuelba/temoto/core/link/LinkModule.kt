package dev.samuelba.temoto.core.link

import android.content.Context
import dagger.Binds
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.android.qualifiers.ApplicationContext
import dagger.hilt.components.SingletonComponent
import dev.samuelba.temoto.core.domain.DeckRepository
import dev.samuelba.temoto.core.domain.PairingRepository
import java.io.File

@Module
@InstallIn(SingletonComponent::class)
internal abstract class LinkModule {
    @Binds
    abstract fun deck(impl: LinkedDeckRepository): DeckRepository

    @Binds
    abstract fun pairing(impl: LinkPairingRepository): PairingRepository

    @Binds
    abstract fun card(impl: AndroidPhoneCard): PhoneCard

    @Binds
    abstract fun cable(impl: UsbCable): Cable

    @Binds
    abstract fun radio(impl: WifiRadio): Radio

    @Binds
    abstract fun discovery(impl: NsdDiscovery): Discovery
}

@Module
@InstallIn(SingletonComponent::class)
internal object LinkProviders {
    @Provides
    fun cache(@ApplicationContext context: Context) = DeckCache(File(context.noBackupFilesDir, "decks"))
}
