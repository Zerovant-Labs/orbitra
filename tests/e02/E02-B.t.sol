// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

import {OrbitraVault} from "../../contracts/external/settlement/OrbitraVault.sol";

contract VaultFoundationTest {
    function testFoundationRejectsReceipt() external {
        OrbitraVault vault = new OrbitraVault();
        (bool ok, bytes memory data) = address(vault).call(abi.encodeCall(vault.receiveCctp, ("", "")));
        require(!ok && keccak256(data) == keccak256(abi.encodeWithSelector(OrbitraVault.Unavailable.selector)));
    }
}
