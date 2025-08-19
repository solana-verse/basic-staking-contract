use anchor_lang::prelude::*;

declare_id!("D8mmAzhwSdT9uwBULz5bhiLTWdaHtS7HhGvnT2BNV9ox");

#[program]
pub mod basic_staking_program {
    use super::*;

    pub fn initialize(ctx: Context<Initialize>, reward_rate: u64) -> Result<()> {
        let pool = &mut ctx.accounts.pool;
        pool.admin = ctx.accounts.user.key();
        pool.reward_rate_per_slot = reward_rate;
        pool.vault = ctx.accounts.stake.key();
        pool.pool_bump = ctx.bumps.pool;
        pool.vault_bump = ctx.bumps.stake;

        msg!(
            "✅ Pool initialized. Admin={}, Vault={}, Reward/slot={}",
            pool.admin,
            pool.vault,
            pool.reward_rate_per_slot
        );

        Ok(())
    }
}

//Initialize

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub user: Signer<'info>,
    #[account(
        init,
        payer = user,
        space = 8 + Pool::INIT_SPACE,
        seeds = [b"pool"],
        bump
    )]
    pub pool: Account<'info, Pool>,
    #[account(
        init,
        payer=user,
        space=8+StakeData::INIT_SPACE,
        seeds=[b"staking",user.key().as_ref()],
        bump
    )]
    pub stake: Account<'info, StakeData>,
    pub system_program: Program<'info, System>,
}

#[account]
#[derive(InitSpace)]
pub struct StakeData {
    pub bump: u8,
}

#[account]
#[derive(InitSpace)]
pub struct Pool {
    pub admin: Pubkey,
    pub reward_rate_per_slot: u64,
    pub vault: Pubkey,
    pub pool_bump: u8,
    pub vault_bump: u8,
}

// Stake
// #[derive(Accounts)]
// pub struct Stake<'info> {
//     #[account(mut)]
//     pub user: Signer<'info>,
//     #[account(
//         mut,
//         seeds=[b"staking",user.key().as_ref()],
//         bump
//     )]
//     pub stake: Account<'info, StakeData>,
//     #[account(
//         mut,
//         seeds=[b"pool"],
//         bump
//     )]
//     pub pool: Account<'info, Pool>,
// }
