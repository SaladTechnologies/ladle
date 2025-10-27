use alloy::sol;

// Disperse.app contract interface
sol! {
    #[sol(rpc)]
    interface IDisperse {
        function disperseEther(address[] recipients, uint256[] values) external payable;
        function disperseToken(address token, address[] recipients, uint256[] values) external;
    }
}
