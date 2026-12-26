package dev.samuelba.temoto.core.link

import dagger.Binds
import dagger.Module
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import dev.samuelba.temoto.core.domain.DeckRepository
import dev.samuelba.temoto.core.domain.PairingRepository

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
    abstract fun discovery(impl: NsdDiscovery): Discovery
}
