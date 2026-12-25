// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

import {VaultFixture, VMF} from "./E02-INV.t.sol";

// Feasibility only, not a shipped path: see docs/testing/safe-feasibility.md.
// Real Safe 1.4.1 code from a Sepolia fork, local vault with mock USDC and CCTP. Nothing is broadcast.
// Run: ORBITRA_SEPOLIA_FORK_RPC=<url> forge test --match-contract SafeReclaimForkTest

interface VmFork {
    function envOr(string calldata name, string calldata fallbackValue) external returns (string memory);
    function skip(bool skipTest) external;
    function createSelectFork(string calldata url) external returns (uint256);
    function addr(uint256 privateKey) external pure returns (address);
    function sign(uint256 privateKey, bytes32 digest) external pure returns (uint8 v, bytes32 r, bytes32 s);
    function expectRevert(bytes calldata revertData) external;
}

interface ISafeFactory {
    function createProxyWithNonce(address singleton, bytes calldata initializer, uint256 saltNonce)
        external
        returns (address);
}

interface ISafe {
    function setup(
        address[] calldata owners,
        uint256 threshold,
        address to,
        bytes calldata data,
        address fallbackHandler,
        address paymentToken,
        uint256 payment,
        address paymentReceiver
    ) external;
    function getTransactionHash(
        address to,
        uint256 value,
        bytes calldata data,
        uint8 operation,
        uint256 safeTxGas,
        uint256 baseGas,
        uint256 gasPrice,
        address gasToken,
        address refundReceiver,
        uint256 nonce
    ) external view returns (bytes32);
    function execTransaction(
        address to,
        uint256 value,
        bytes calldata data,
        uint8 operation,
        uint256 safeTxGas,
        uint256 baseGas,
        uint256 gasPrice,
        address gasToken,
        address refundReceiver,
        bytes calldata signatures
    ) external returns (bool);
    function nonce() external view returns (uint256);
    function getThreshold() external view returns (uint256);
}

contract SafeReclaimForkTest is VaultFixture {
    VmFork private constant VM = VmFork(0x7109709ECfa91a80626fF3989D68f67F5b1DD12D);
    // Canonical Safe 1.4.1 deployment addresses; the test fails if Sepolia has no code there.
    ISafeFactory private constant FACTORY = ISafeFactory(0x4e1DCf7AD4e460CfD30791CCC4F9c8a4f820ec67);
    address private constant SINGLETON = 0x29fcB43b46531BcA003ddC8FCB67FFE91900C762;
    address private constant FALLBACK = 0xfd0732Dc9E303f09fCEf3a7388Ad10A83459Ec99;
    bytes32 private constant D = keccak256("safe digest");

    uint256[3] private keys; // ordered by owner address, as Safe requires

    function testTwoOfThreeSafeReclaimsOnce() external {
        string memory rpc = VM.envOr("ORBITRA_SEPOLIA_FORK_RPC", "");
        if (bytes(rpc).length == 0) {
            VM.skip(true);
            return;
        }
        VM.createSelectFork(rpc);
        require(address(FACTORY).code.length != 0 && SINGLETON.code.length != 0, "no Safe on this chain");

        ISafe safe = _safe();
        require(safe.getThreshold() == 2, "threshold");
        _deploy();
        uint256 net = 1_500_000;
        vault.receiveCctp(_message(vault, keccak256("safe nonce"), D, address(safe), net, 0, 0, 1), hex"01");
        VMF.warp(block.timestamp + 86400);

        // No single owner is the beneficiary.
        VMF.prank(VM.addr(keys[0]));
        VMF.expectRevert(_err(1));
        vault.reclaim(D);

        bytes memory data = abi.encodeCall(vault.reclaim, (D));
        bytes memory one = _signatures(safe, data, 1);
        VM.expectRevert(abi.encodeWithSignature("Error(string)", "GS020"));
        _exec(safe, data, one);

        require(_exec(safe, data, _signatures(safe, data, 2)), "not executed");
        require(token.balanceOf(address(safe)) == net, "Safe not paid");
        (,,,,, uint8 state) = vault.claims(D);
        require(state == 4, "not reclaimed");

        bytes memory again = _signatures(safe, data, 2);
        VM.expectRevert(abi.encodeWithSignature("Error(string)", "GS013"));
        _exec(safe, data, again);
        require(token.balanceOf(address(safe)) == net, "paid twice");
    }

    function _safe() private returns (ISafe) {
        for (uint256 i; i < 3; i++) {
            // Derived throwaway keys, fork only.
            uint256 key = uint256(keccak256(abi.encode("orbitra safe owner", i)));
            uint256 j = i;
            while (j != 0 && VM.addr(keys[j - 1]) > VM.addr(key)) {
                keys[j] = keys[j - 1];
                j--;
            }
            keys[j] = key;
        }
        address[] memory owners = new address[](3);
        for (uint256 i; i < 3; i++) {
            owners[i] = VM.addr(keys[i]);
        }
        bytes memory init =
            abi.encodeCall(ISafe.setup, (owners, 2, address(0), "", FALLBACK, address(0), 0, address(0)));
        return ISafe(FACTORY.createProxyWithNonce(SINGLETON, init, uint256(D)));
    }

    function _signatures(ISafe safe, bytes memory data, uint256 count) private view returns (bytes memory out) {
        bytes32 hash =
            safe.getTransactionHash(address(vault), 0, data, 0, 0, 0, 0, address(0), address(0), safe.nonce());
        for (uint256 i; i < count; i++) {
            (uint8 v, bytes32 r, bytes32 s) = VM.sign(keys[i], hash);
            out = abi.encodePacked(out, r, s, v);
        }
    }

    function _exec(ISafe safe, bytes memory data, bytes memory signatures) private returns (bool) {
        return safe.execTransaction(address(vault), 0, data, 0, 0, 0, 0, address(0), address(0), signatures);
    }
}
