# Open decisions and blockers

|ID|Accountable owner / affected scope|Safe state, next experiment and exit condition|
|---|---|---|
|P0|Founder · all implementation|Hold H0 until review and explicit planning digest approval including ADR-R4-001. No financial activity.|
|HOST|Host operator · H0|Local only. Verify Node 22.22.0, Forge 1.5.1, solc 0.8.30, Python dependencies, two isolated clones and server resources. Obtain separate remote authorization and verify exact branch rights before worker release.|
|B01|E03 and operator · Circle|Prove exact deployed Stellar WASM, EVM code, current mappings, simulation and fee payer from pinned build and manifest. No new burns until authorized and matched.|
|B02|E04 and operator · OFT|Reproduce pinned dependencies and notices, verify getters for both peers, DVN, executor, native fee payer and refund. No current availability claim.|
|B03|E05 and operator · ITS|Reconcile registry versus deployed WASM, token manager, trust, gas and hub registration. Hold on reset or mismatch.|
|B04|L0 and reviewer · supply chain|Record dependency license/SBOM, SDK connector support, archive, RPC quotas and explorer checks. Confirm font license redistribution. No official submission claim from historical waiver.|
|B07|Human operator · all deployment and proof batches|Separate written identity, amounts, native ceilings, validated endpoint, testnet epoch, time window and deployment approval. No mainnet.|
|B08|E06 · persistence|Reproduce T-020, run actual Postgres migration, forced RLS, concurrency, transactional error and restore drills with two independent clients. No release on failure.|
|R3|E06/E03 plus operator · J01/J04/J05|Retrieve original partial records securely. Reconcile existing burn 79380e93… and attestation against mint and actual fundedAt before any further attempt. No duplicate payment. Reproduce all 13 complete cases at accepted revision.|
|S2|E03 and E02 · SET-01 and J07|Hold governed inbound and splits. Prove unique authenticated on-chain attribution, unsolicited-fund quarantine and recovery. Failing that, retain assisted funding and Lab, request scope review.|
|AUTH|E01/E06 · J02–05|Reject new signing on divergent grant, fee, address or digest. Run F01/F03/A12/A62/I01 vectors and ensure ledger/claim agreement.|
|REVIEW|Independent human reviewer · G6/G7|No self-acceptance. Reproduce canonical evidence on separate host. Signed gate names exact reviewed head and remaining limitations.|
|EXTERNAL|Founder and protocol reviewer · SET-12/17, R groups|Keep disabled until actual external target, operational budget, deployment evidence and applicable legal/privacy review. Reject unverified route or guarantee.|

Historical B05 waiver, B06 foundation and prior release exceptions stay historical. Unavailable critical checks block affected acceptance only.
