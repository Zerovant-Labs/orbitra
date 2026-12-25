// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

import {VaultFixture, VMF} from "./E02-INV.t.sol";

interface VmRevert {
    function mockCallRevert(address target, bytes calldata data, bytes calldata revertData) external;
}

/// Deterministic recovery edges that the other e02 tests reach only by fuzzing, or not at all.
contract VaultRecoveryEdgeTest is VaultFixture {
    bytes32 private constant D = keccak256("digest");
    address private constant ALICE = address(0xA11CE);

    function setUp() public {
        _deploy();
    }

    function _fund(uint256 net) private {
        vault.receiveCctp(_message(vault, keccak256("nonce"), D, ALICE, net, 0, 0, 1), hex"01");
    }

    function _expect13OnRetryAndReclaim(uint32 nextAttempt) private {
        VMF.prank(ALICE);
        VMF.expectRevert(_err(13));
        vault.execute(D, nextAttempt);
        VMF.prank(ALICE);
        VMF.expectRevert(_err(13));
        vault.reclaim(D);
    }

    function testReclaimOneSecondAfterTimeout() external {
        _fund(1e6);
        VMF.warp(START + 86401);
        VMF.prank(ALICE);
        vault.reclaim(D);
        require(token.balanceOf(ALICE) == 1e6, "not paid");
        _expect13OnRetryAndReclaim(1);
    }

    function testNoRetryOrReclaimAfterSpent() external {
        _fund(1e6);
        VMF.prank(ALICE);
        vault.execute(D, 1);
        VMF.warp(START + 86401);
        _expect13OnRetryAndReclaim(2);
        require(token.balanceOf(ALICE) == 0 && token.balanceOf(address(ref)) == 1e6, "paid twice");
    }

    /// Only capacity rejection (15) skips the delay: any other destination revert grants nothing.
    function testOtherRevertsGrantNoEarlyReclaim() external {
        _fund(1e6);
        bytes[3] memory reverts = [_err(14), bytes(""), abi.encodeWithSignature("Error(string)", "paused")];
        VMF.warp(START + 86399);
        for (uint256 i; i < reverts.length; i++) {
            VmRevert(address(VMF)).mockCallRevert(address(ref), abi.encodeWithSelector(ref.deposit.selector), reverts[i]);
            VMF.prank(ALICE);
            (bool ok,) = address(vault).call(abi.encodeCall(vault.execute, (D, 1)));
            require(!ok, "revert swallowed");
            (,,,, uint32 lastAttempt, uint8 state) = vault.claims(D);
            require(state == 1 && lastAttempt == 0, "claim moved");
            VMF.prank(ALICE);
            VMF.expectRevert(_err(13));
            vault.reclaim(D);
        }
        VMF.warp(START + 86400);
        VMF.prank(ALICE);
        vault.reclaim(D);
        require(token.balanceOf(ALICE) == 1e6, "not paid");
    }

    function testNoSecondReclaimAfterRejectionBeforeTimeout() external {
        _fund(CAPACITY + 1);
        VMF.prank(ALICE);
        vault.execute(D, 1);
        VMF.prank(ALICE);
        vault.reclaim(D);
        _expect13OnRetryAndReclaim(2);
        require(token.balanceOf(ALICE) == CAPACITY + 1, "paid other than once");
    }

    function testRejectedClaimRefusesWrongAccountAndStaleAttempt() external {
        _fund(CAPACITY + 1);
        VMF.prank(ALICE);
        vault.execute(D, 1);

        // Still before the 24h delay: the rejection alone made the claim recoverable.
        VMF.expectRevert(_err(1));
        vault.execute(D, 2);
        VMF.expectRevert(_err(1));
        vault.reclaim(D);
        for (uint32 bad = 0; bad <= 3; bad += bad == 0 ? 1 : 2) {
            VMF.prank(ALICE);
            VMF.expectRevert(_err(13));
            vault.execute(D, bad);
        }

        // The capacity is immutable, so a retry of the same net is rejected again; only reclaim pays.
        VMF.prank(ALICE);
        vault.execute(D, 2);
        (,,,,, uint8 state) = vault.claims(D);
        require(state == 2 && token.balanceOf(address(vault)) == CAPACITY + 1, "retry moved funds");
        VMF.prank(ALICE);
        vault.reclaim(D);
        require(token.balanceOf(ALICE) == CAPACITY + 1, "reclaim not exact net");
        require(token.balanceOf(address(vault)) == 0, "funds left behind");
    }
}
