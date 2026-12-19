// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

import {OrbitraTestOFT} from "../../contracts/external/rail-layerzero/OrbitraTestOFT.sol";

contract MockLzEndpoint {
    address public lastDelegate;

    function setDelegate(address _delegate) external {
        lastDelegate = _delegate;
    }

    function relay(
        OrbitraTestOFT oft,
        uint32 srcEid,
        bytes32 sender,
        uint64 nonce,
        bytes32 guid,
        bytes calldata message
    ) external {
        oft.lzReceive(
            OrbitraTestOFT.Origin({srcEid: srcEid, sender: sender, nonce: nonce}),
            guid,
            message,
            address(this),
            bytes("")
        );
    }
}

contract Attacker {
    function callMint(address oft, address to, uint256 amount) external returns (bool ok) {
        (ok, ) = oft.call(abi.encodeWithSignature("mint(address,uint256)", to, amount));
    }

    function callSetPeer(OrbitraTestOFT oft, bytes32 peer) external {
        oft.setPeer(peer);
    }

    function callLzReceive(
        OrbitraTestOFT oft,
        uint32 srcEid,
        bytes32 sender,
        uint64 nonce,
        bytes32 guid,
        bytes calldata message
    ) external {
        oft.lzReceive(
            OrbitraTestOFT.Origin({srcEid: srcEid, sender: sender, nonce: nonce}),
            guid,
            message,
            address(this),
            bytes("")
        );
    }
}

contract TokenHolder {
    function doTransfer(OrbitraTestOFT oft, address to, uint256 value) external returns (bool) {
        return oft.transfer(to, value);
    }

    function doApprove(OrbitraTestOFT oft, address spender, uint256 value) external returns (bool) {
        return oft.approve(spender, value);
    }

    function doTransferFrom(
        OrbitraTestOFT oft,
        address from,
        address to,
        uint256 value
    ) external returns (bool) {
        return oft.transferFrom(from, to, value);
    }
}

contract E04PTest {
    struct RelayParams {
        uint32 srcEid;
        bytes32 sender;
        uint64 nonce;
        bytes32 guid;
        bytes message;
    }

    uint32 internal constant LOCAL_EID = 40161;
    uint32 internal constant STELLAR_EID = 40600;
    bytes32 internal constant STELLAR_PEER = keccak256("orbitra.stellar.testnet.adapter.v1");
    bytes32 internal constant WRONG_PEER = keccak256("orbitra.untrusted.peer");
    bytes32 internal constant GUID_1 = keccak256("orbitra.lz.guid.1");
    bytes32 internal constant GUID_2 = keccak256("orbitra.lz.guid.2");
    bytes32 internal constant GUID_3 = keccak256("orbitra.lz.guid.3");

    function testFoundationReportsUnavailable() external {
        OrbitraTestOFT oft = new OrbitraTestOFT(
            0x6EDCE65403992e310A62460808c4b910D972f10f,
            address(this)
        );

        require(oft.LOCAL_EID() == LOCAL_EID, "wrong local EID");
        require(oft.STELLAR_EID() == STELLAR_EID, "wrong stellar EID");
        require(oft.endpoint() == oft.SEPOLIA_ENDPOINT(), "wrong sepolia endpoint");

        (bool ok, bytes memory ret) = address(oft).call(
            abi.encodeWithSelector(OrbitraTestOFT.foundationStatus.selector)
        );
        _assertRevertSelector(ok, ret, OrbitraTestOFT.Unavailable.selector);
    }

    function testOAppV2InterfaceGettersAndAllowInitializePath() external {
        MockLzEndpoint mockEndpoint = new MockLzEndpoint();
        OrbitraTestOFT oft = new OrbitraTestOFT(address(mockEndpoint), address(this));

        require(oft.peers(STELLAR_EID) == bytes32(0), "initial peer must be zero");
        require(
            !oft.allowInitializePath(
                OrbitraTestOFT.Origin({srcEid: STELLAR_EID, sender: STELLAR_PEER, nonce: 1})
            ),
            "path must not allow init before peer"
        );
        oft.setPeer(STELLAR_PEER);
        require(oft.peers(STELLAR_EID) == STELLAR_PEER, "peer getter mismatch");
        require(oft.nextNonce(STELLAR_EID, STELLAR_PEER) == 0, "unordered nextNonce must be 0");
        (uint64 senderVer, uint64 receiverVer) = oft.oAppVersion();
        require(senderVer == 1 && receiverVer == 1, "unexpected oAppVersion");
        require(
            oft.allowInitializePath(
                OrbitraTestOFT.Origin({srcEid: STELLAR_EID, sender: STELLAR_PEER, nonce: 1})
            ),
            "valid path must allow init"
        );
        require(
            !oft.allowInitializePath(
                OrbitraTestOFT.Origin({srcEid: STELLAR_EID, sender: WRONG_PEER, nonce: 1})
            ),
            "wrong peer must not allow init"
        );
    }

    function testZeroInitialSupplyAndNoArbitraryMint() external {
        MockLzEndpoint mockEndpoint = new MockLzEndpoint();
        OrbitraTestOFT oft = new OrbitraTestOFT(address(mockEndpoint), address(this));
        Attacker attacker = new Attacker();

        require(
            keccak256(bytes(oft.name())) == keccak256(bytes("Orbitra Test OFT")),
            "wrong name"
        );
        require(keccak256(bytes(oft.symbol())) == keccak256(bytes("ORBLZ")), "wrong symbol");
        require(oft.decimals() == 6, "wrong decimals");
        require(oft.totalSupply() == 0, "initial supply must be zero");
        require(oft.lastNonce() == 0, "initial nonce must be zero");

        (bool mintByDelegateOk, ) = address(oft).call(
            abi.encodeWithSignature("mint(address,uint256)", address(this), uint256(1_000_000))
        );
        require(!mintByDelegateOk, "delegate mint selector must fail");

        bool mintByAttackerOk = attacker.callMint(address(oft), address(attacker), 1_000_000);
        require(!mintByAttackerOk, "attacker mint selector must fail");

        (bool zeroPeerOk, bytes memory zeroPeerRet) = address(oft).call(
            abi.encodeWithSelector(OrbitraTestOFT.setPeer.selector, bytes32(0))
        );
        _assertRevertSelector(zeroPeerOk, zeroPeerRet, OrbitraTestOFT.InvalidPeer.selector);

        (bool attackerPeerOk, bytes memory attackerPeerRet) = address(attacker).call(
            abi.encodeWithSelector(Attacker.callSetPeer.selector, oft, STELLAR_PEER)
        );
        _assertRevertSelector(
            attackerPeerOk,
            attackerPeerRet,
            OrbitraTestOFT.UnauthorizedDelegate.selector
        );

        oft.setPeer(STELLAR_PEER);
        require(oft.peerStellar() == STELLAR_PEER, "peer not set");

        (bool resetPeerOk, bytes memory resetPeerRet) = address(oft).call(
            abi.encodeWithSelector(OrbitraTestOFT.setPeer.selector, WRONG_PEER)
        );
        _assertRevertSelector(resetPeerOk, resetPeerRet, OrbitraTestOFT.PeerAlreadySet.selector);

        bytes memory payload = _encodePayload(address(uint160(0xA11CE)), 1_000_000);

        (bool attackerLzOk, bytes memory attackerLzRet) = address(attacker).call(
            abi.encodeWithSelector(
                Attacker.callLzReceive.selector,
                oft,
                STELLAR_EID,
                STELLAR_PEER,
                uint64(1),
                GUID_1,
                payload
            )
        );
        _assertRevertSelector(
            attackerLzOk,
            attackerLzRet,
            OrbitraTestOFT.InvalidEndpoint.selector
        );

        (bool delegateLzOk, bytes memory delegateLzRet) = address(oft).call(
            abi.encodeWithSelector(
                OrbitraTestOFT.lzReceive.selector,
                OrbitraTestOFT.Origin({srcEid: STELLAR_EID, sender: STELLAR_PEER, nonce: 1}),
                GUID_1,
                payload,
                address(this),
                bytes("")
            )
        );
        _assertRevertSelector(
            delegateLzOk,
            delegateLzRet,
            OrbitraTestOFT.InvalidEndpoint.selector
        );

        require(oft.totalSupply() == 0, "supply must remain zero");
    }

    function testRejectsWrongSrcEidWrongPeerExtraDataAndReplay() external {
        MockLzEndpoint mockEndpoint = new MockLzEndpoint();
        OrbitraTestOFT oft = new OrbitraTestOFT(address(mockEndpoint), address(this));
        address recipient = address(uint160(0xA11CE));
        bytes memory validMsg = _encodePayload(recipient, 5_000_000);

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(STELLAR_EID, STELLAR_PEER, 1, GUID_1, validMsg),
            OrbitraTestOFT.InvalidPeer.selector
        );

        oft.setPeer(STELLAR_PEER);

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(LOCAL_EID, STELLAR_PEER, 1, GUID_1, validMsg),
            OrbitraTestOFT.InvalidSrcEid.selector
        );

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(STELLAR_EID, WRONG_PEER, 1, GUID_1, validMsg),
            OrbitraTestOFT.InvalidPeer.selector
        );

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(STELLAR_EID, STELLAR_PEER, 0, GUID_1, validMsg),
            OrbitraTestOFT.InvalidNonce.selector
        );

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(STELLAR_EID, STELLAR_PEER, 1, bytes32(0), validMsg),
            OrbitraTestOFT.ReplayDetected.selector
        );

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(
                STELLAR_EID,
                STELLAR_PEER,
                1,
                GUID_1,
                abi.encodePacked(bytes32(uint256(uint160(recipient))), bytes7(uint56(1)))
            ),
            OrbitraTestOFT.ArbitraryDataForbidden.selector
        );

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(
                STELLAR_EID,
                STELLAR_PEER,
                1,
                GUID_1,
                abi.encodePacked(validMsg, bytes1(0x01))
            ),
            OrbitraTestOFT.ArbitraryDataForbidden.selector
        );

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(
                STELLAR_EID,
                STELLAR_PEER,
                1,
                GUID_1,
                abi.encodePacked(validMsg, bytes32(uint256(1)))
            ),
            OrbitraTestOFT.ArbitraryDataForbidden.selector
        );

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(
                STELLAR_EID,
                STELLAR_PEER,
                1,
                GUID_1,
                abi.encodePacked(
                    bytes32((uint256(1) << 160) | uint256(uint160(recipient))),
                    uint64(5_000_000)
                )
            ),
            OrbitraTestOFT.InvalidRecipient.selector
        );

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(
                STELLAR_EID,
                STELLAR_PEER,
                1,
                GUID_1,
                abi.encodePacked(bytes32(0), uint64(5_000_000))
            ),
            OrbitraTestOFT.InvalidRecipient.selector
        );

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(
                STELLAR_EID,
                STELLAR_PEER,
                1,
                GUID_1,
                _encodePayload(recipient, 0)
            ),
            OrbitraTestOFT.ZeroAmount.selector
        );

        require(oft.totalSupply() == 0, "all rejected messages must leave totalSupply zero");
        require(oft.lastNonce() == 0, "lastNonce must remain zero");

        mockEndpoint.relay(oft, STELLAR_EID, STELLAR_PEER, 1, GUID_1, validMsg);
        require(oft.totalSupply() == 5_000_000, "valid mint failed");

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(STELLAR_EID, STELLAR_PEER, 1, GUID_2, validMsg),
            OrbitraTestOFT.InvalidNonce.selector
        );

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(STELLAR_EID, STELLAR_PEER, 2, GUID_1, validMsg),
            OrbitraTestOFT.ReplayDetected.selector
        );

        require(oft.totalSupply() == 5_000_000, "replay must not mint");
    }

    function testLzReceiveMintsExactBackingAndTracksRemoteSupply() external {
        MockLzEndpoint mockEndpoint = new MockLzEndpoint();
        OrbitraTestOFT oft = new OrbitraTestOFT(address(mockEndpoint), address(this));
        TokenHolder alice = new TokenHolder();
        TokenHolder bob = new TokenHolder();

        require(oft.peers(STELLAR_EID) == bytes32(0), "initial peer must be zero");
        require(
            !oft.allowInitializePath(
                OrbitraTestOFT.Origin({srcEid: STELLAR_EID, sender: STELLAR_PEER, nonce: 1})
            ),
            "path must not allow init before peer"
        );
        oft.setPeer(STELLAR_PEER);
        require(oft.peers(STELLAR_EID) == STELLAR_PEER, "peer getter mismatch");
        require(oft.nextNonce(STELLAR_EID, STELLAR_PEER) == 0, "unordered nextNonce must be 0");
        (uint64 senderVer, uint64 receiverVer) = oft.oAppVersion();
        require(senderVer == 1 && receiverVer == 1, "unexpected oAppVersion");
        require(
            oft.allowInitializePath(
                OrbitraTestOFT.Origin({srcEid: STELLAR_EID, sender: STELLAR_PEER, nonce: 1})
            ),
            "valid path must allow init"
        );
        require(
            !oft.allowInitializePath(
                OrbitraTestOFT.Origin({srcEid: STELLAR_EID, sender: WRONG_PEER, nonce: 1})
            ),
            "wrong peer must not allow init"
        );

        bytes memory payload1 = _encodePayload(address(alice), 25_500_000);
        mockEndpoint.relay(oft, STELLAR_EID, STELLAR_PEER, 1, GUID_1, payload1);

        require(oft.balanceOf(address(alice)) == 25_500_000, "alice balance mismatch");
        require(oft.totalSupply() == 25_500_000, "totalSupply mismatch after mint 1");
        require(oft.lastNonce() == 1, "lastNonce mismatch after mint 1");
        require(oft.processedGuids(GUID_1), "guid 1 not marked processed");

        bytes memory payload2 = _encodePayload(address(bob), 10_250_000);
        mockEndpoint.relay(oft, STELLAR_EID, STELLAR_PEER, 2, GUID_2, payload2);

        require(oft.balanceOf(address(bob)) == 10_250_000, "bob balance mismatch");
        require(oft.totalSupply() == 35_750_000, "totalSupply mismatch after mint 2");
        require(oft.lastNonce() == 2, "lastNonce mismatch after mint 2");
        require(oft.processedGuids(GUID_2), "guid 2 not marked processed");

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(STELLAR_EID, STELLAR_PEER, 2, GUID_3, payload2),
            OrbitraTestOFT.InvalidNonce.selector
        );

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(STELLAR_EID, STELLAR_PEER, 1, GUID_3, payload1),
            OrbitraTestOFT.InvalidNonce.selector
        );

        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(STELLAR_EID, STELLAR_PEER, 3, GUID_1, payload1),
            OrbitraTestOFT.ReplayDetected.selector
        );

        require(oft.totalSupply() == 35_750_000, "totalSupply changed after replay attempts");
        require(oft.lastNonce() == 2, "lastNonce changed after replay attempts");

        require(alice.doTransfer(oft, address(bob), 5_500_000), "transfer failed");
        require(oft.balanceOf(address(alice)) == 20_000_000, "alice balance post transfer");
        require(oft.balanceOf(address(bob)) == 15_750_000, "bob balance post transfer");

        require(alice.doApprove(oft, address(bob), 4_000_000), "approve failed");
        require(
            bob.doTransferFrom(oft, address(alice), address(bob), 4_000_000),
            "transferFrom failed"
        );
        require(oft.allowance(address(alice), address(bob)) == 0, "allowance not decremented");
        require(oft.balanceOf(address(alice)) == 16_000_000, "alice balance post transferFrom");
        require(oft.balanceOf(address(bob)) == 19_750_000, "bob balance post transferFrom");
        require(oft.totalSupply() == 35_750_000, "erc20 transfers must preserve supply");
    }

    function testAllowsOutOfOrderNonceAndBlocksDuplicateOrReplay() external {
        MockLzEndpoint mockEndpoint = new MockLzEndpoint();
        OrbitraTestOFT oft = new OrbitraTestOFT(address(mockEndpoint), address(this));
        oft.setPeer(STELLAR_PEER);

        address recipient = address(uint160(0xBEEF));
        bytes memory msgHigh = _encodePayload(recipient, 2_000_000);
        bytes memory msgLow = _encodePayload(recipient, 1_000_000);

        mockEndpoint.relay(oft, STELLAR_EID, STELLAR_PEER, 5, GUID_2, msgHigh);
        require(oft.balanceOf(recipient) == 2_000_000, "nonce 5 mint mismatch");
        require(oft.processedNonces(STELLAR_EID, STELLAR_PEER, 5), "nonce 5 not recorded");
        require(oft.lastNonce() == 5, "lastNonce should track high watermark");

        // Out-of-order nonce 2 must settle without bricking the asset.
        mockEndpoint.relay(oft, STELLAR_EID, STELLAR_PEER, 2, GUID_1, msgLow);
        require(oft.balanceOf(recipient) == 3_000_000, "out-of-order nonce 2 mint mismatch");
        require(oft.processedNonces(STELLAR_EID, STELLAR_PEER, 2), "nonce 2 not recorded");
        require(oft.lastNonce() == 5, "lastNonce must not decrease");

        // Replaying either processed nonce or guid must still revert.
        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(STELLAR_EID, STELLAR_PEER, 2, GUID_3, msgLow),
            OrbitraTestOFT.InvalidNonce.selector
        );
        _expectRelayRevert(
            mockEndpoint,
            oft,
            RelayParams(STELLAR_EID, STELLAR_PEER, 6, GUID_1, msgLow),
            OrbitraTestOFT.ReplayDetected.selector
        );
        require(oft.totalSupply() == 3_000_000, "supply must stay unchanged after reverts");
    }

    function _encodePayload(
        address recipient,
        uint64 amountSd
    ) internal pure returns (bytes memory) {
        return abi.encodePacked(bytes32(uint256(uint160(recipient))), amountSd);
    }

    function _expectRelayRevert(
        MockLzEndpoint ep,
        OrbitraTestOFT oft,
        RelayParams memory p,
        bytes4 expectedSelector
    ) internal {
        bytes memory callData = abi.encodeWithSelector(
            MockLzEndpoint.relay.selector,
            oft,
            p.srcEid,
            p.sender,
            p.nonce,
            p.guid,
            p.message
        );
        (bool ok, bytes memory ret) = address(ep).call(callData);
        _assertRevertSelector(ok, ret, expectedSelector);
    }

    function _assertRevertSelector(
        bool ok,
        bytes memory ret,
        bytes4 expectedSelector
    ) internal pure {
        require(!ok, "expected revert");
        require(ret.length >= 4, "missing error selector");
        bytes4 actual = bytes4(ret[0]) |
            (bytes4(ret[1]) >> 8) |
            (bytes4(ret[2]) >> 16) |
            (bytes4(ret[3]) >> 24);
        require(actual == expectedSelector, "unexpected error selector");
    }
}