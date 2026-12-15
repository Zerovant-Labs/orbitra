# Environment contract
LOCAL uses isolated Compose services, offline fixtures and ephemeral credentials. Tests allocate a fresh DB per executor. TESTNET refuses fixture manifests, automatic provider fallback, unknown chain IDs and unsigned configuration. Fail startup on absent required values, wrong checksum, server/browser mismatch or unrecognized ORBITRA_ options. Mainnet support is absent from H binaries.

Proposed orbitra.zerovant-labs.tech requires owner DNS approval. Derive canonical links from approved HTTPS origin. Keep operator contact and private RPCs out of client config. Release manifest binds epoch, SHA, spec, network, provider, fees, ABI and code hashes, assets, peers, trust settings, roles and consent references. Changes need a reviewed digest.
